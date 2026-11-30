//! The Link Arp: one pool per layer and instrument of the keys down right now, the layer's tiles
//! from their On to their Off, its live keys and its MIDI Notes In keys, and a key a Retrig hit
//! brings for the Arp Gate of the time to its next hit. The pool plays one turn at a time in Mode
//! order every Arp Speed: on the warped clock while the transport plays, Synced on the Speed's
//! grid from Play or Free from the first key into an empty pool, and at the internal tempo from
//! that key while it does not. Keys joining or leaving keep the pattern's place; it starts again
//! from its first note only from an empty pool. A pitched turn lasts the Gate of a turn; a struck
//! one (Drum, Sampler, MIDI Drum) keeps its own length, and its key's release still ends its hit.
//! Each turn presses its key again at the layer's X/Y lanes as they are then.

use super::held_keys::{KeyEvent, KeyPress, Sound};
use super::link_arp_clock::{first_turn, is_due, turn_after, ArpTime};
use super::link_arp_order::{octave_up, NoteId, Pass, Pattern};
use super::modulation::sampler::{lane_controls, press_at_lanes};
use super::modulation::RoutedMusicalEvents;
use super::{ArpMode, InstrumentType, NativeLinkArp, NativeRunner};
use crate::protocol::MIN_NOTE_DURATION_MS;
use platform_core::{INSTRUMENT_COUNT, LAYER_COUNT};

/// A key down in a pool: its press, and for a Retrig hit's key the place its presence ends.
#[derive(Clone, Debug)]
pub(super) struct PoolKey {
    pub(super) press: KeyPress,
    pub(super) until: Option<u64>,
}

/// One instrument's keys down on one layer, in the order they joined, with where its pattern is:
/// the turn it plays next, the pass's Rotating step and Random draw, and when that turn falls.
#[derive(Clone, Debug, Default)]
pub(super) struct ArpPool {
    pub(super) keys: Vec<PoolKey>,
    place: usize,
    rotation: usize,
    seed: u32,
    pub(super) next: Option<ArpTime>,
}

impl ArpPool {
    /// Lets go of the pool's key `pitch` on `pad`, or with no pad on every pad.
    fn let_go(&mut self, pitch: u8, pad: Option<u8>) {
        self.keys.retain(|key| {
            key.press.pitch != pitch || pad.is_some_and(|pad| key.press.sound.pad() != Some(pad))
        });
    }

    /// The note the pool plays next, or None once its pass is over.
    fn upcoming(
        &self,
        arp: &NativeLinkArp,
        struck: impl Fn(&KeyPress) -> bool,
    ) -> Option<Option<NoteId>> {
        if self.keys.is_empty() {
            return None;
        }
        Some(Pattern::of(&self.keys, struck, self.pass(arp)).id_at(&self.keys, self.place))
    }

    /// Goes on after keys joined or left from note `id`, if it is still in the pattern, else from
    /// the pattern's place; a pass that was over stays over, so the next turn starts a new one.
    fn follow(
        &mut self,
        id: Option<NoteId>,
        arp: &NativeLinkArp,
        struck: impl Fn(&KeyPress) -> bool,
    ) {
        if self.keys.is_empty() {
            return;
        }
        let pattern = Pattern::of(&self.keys, struck, self.pass(arp));
        let place = match id {
            Some(id) => pattern.place_of(&self.keys, id, self.place),
            None => Some(pattern.turns()),
        };
        if let Some(place) = place {
            self.place = place;
        }
    }

    /// How the pool's current pass goes under `arp`.
    fn pass(&self, arp: &NativeLinkArp) -> Pass {
        Pass {
            mode: arp.mode,
            octaves: arp.octave_spread,
            rotation: self.rotation,
            seed: self.seed,
        }
    }

    /// Drops the Retrig hits' keys whose presence ended by `at`.
    pub(super) fn close_windows(&mut self, at: ArpTime) {
        if let ArpTime::At(at) = at {
            self.keys
                .retain(|key| key.until.is_none_or(|until| until > at));
        }
    }
}

/// The Link Arp's pools, per layer and instrument.
#[derive(Debug)]
pub(super) struct LinkArpState {
    pub(super) pools: [[ArpPool; INSTRUMENT_COUNT]; LAYER_COUNT],
}

impl Default for LinkArpState {
    fn default() -> Self {
        Self {
            pools: std::array::from_fn(|_| std::array::from_fn(|_| ArpPool::default())),
        }
    }
}

impl NativeRunner {
    pub(super) fn clear_all_link_arp_state(&mut self) {
        self.link_arp = LinkArpState::default();
    }

    pub(super) fn clear_link_arp_state_for_layer(&mut self, layer_index: usize) {
        if let Some(pools) = self.link_arp.pools.get_mut(layer_index) {
            *pools = Default::default();
        }
    }

    /// Lets the layer's pools go of the keys `releases` name, playing nothing, as a drain that
    /// forgets another layer's live key does.
    pub(super) fn let_go_of_arp_keys(&mut self, layer_index: usize, releases: &[KeyEvent]) {
        for release in releases {
            if let KeyEvent::Release {
                slot, pitch, pad, ..
            } = release
            {
                if let Some(pool) = self.link_arp.pools[layer_index].get_mut(usize::from(*slot)) {
                    pool.let_go(*pitch, *pad);
                }
            }
        }
    }

    /// Takes every key `drops` names out of every pool.
    pub(super) fn drop_arp_notes(&mut self, drops: impl Fn(&KeyPress) -> bool) {
        for pool in self.link_arp.pools.iter_mut().flatten() {
            pool.keys.retain(|key| !drops(&key.press));
        }
    }

    /// Keeps of every pool only the keys `keeps` names by layer, as Play from Stopped keeps the
    /// live keys down; their turns start again on the warped clock at the next pulse.
    pub(super) fn keep_arp_keys(&mut self, keeps: impl Fn(usize, &KeyPress) -> bool) {
        for (layer, pools) in self.link_arp.pools.iter_mut().enumerate() {
            for pool in pools.iter_mut() {
                pool.keys.retain(|key| keeps(layer, &key.press));
                pool.next = None;
            }
        }
    }

    /// What the layer plays of the presses and releases `landed` at `now` (None while the
    /// transport does not play), with its pools' turns due by then. While its Arp is on, each
    /// release lets its key go from its instrument's pool first, a struck key's release going on
    /// to end its hit, then each press joins its pool, and the pools play their turns due.
    pub(super) fn play_through_arp(
        &mut self,
        layer_index: usize,
        mut landed: RoutedMusicalEvents,
        now: Option<u64>,
    ) -> RoutedMusicalEvents {
        let arp = self.layers[layer_index].link.arp;
        if arp.mode != ArpMode::None {
            landed.keys = self.arpeggiate(layer_index, landed.keys, &arp, self.arp_time(now));
        }
        self.drop_muted_midi_note_ons(&mut landed);
        landed
    }

    fn arpeggiate(
        &mut self,
        layer_index: usize,
        landed: Vec<KeyEvent>,
        arp: &NativeLinkArp,
        now: ArpTime,
    ) -> Vec<KeyEvent> {
        let struck = self.struck_keys();
        let touched = landed.iter().fold(0_u16, |touched, event| match event {
            KeyEvent::Press(KeyPress { slot, .. }) | KeyEvent::Release { slot, .. } => {
                touched | 1 << slot
            }
            _ => touched,
        });
        // Where each touched pool's pattern is before keys join or leave, to go on from there.
        let upcoming: [Option<Option<NoteId>>; INSTRUMENT_COUNT] = std::array::from_fn(|slot| {
            let pool = &self.link_arp.pools[layer_index][slot];
            (touched >> slot & 1 == 1)
                .then(|| pool.upcoming(arp, struck))
                .flatten()
        });
        let mut keys = Vec::with_capacity(landed.len());
        let mut presses = Vec::new();
        for event in landed {
            let pools = &mut self.link_arp.pools[layer_index];
            match event {
                KeyEvent::Press(press) => presses.push(press),
                KeyEvent::Release {
                    slot, pitch, pad, ..
                } => {
                    if let Some(pool) = pools.get_mut(usize::from(slot)) {
                        pool.let_go(pitch, pad);
                    }
                    if struck_slot(&self.instruments, slot) {
                        keys.push(event);
                    }
                }
                KeyEvent::ReleaseAll { slots } => {
                    for (slot, pool) in pools.iter_mut().enumerate() {
                        if slots >> slot & 1 == 1 {
                            pool.keys.clear();
                        }
                    }
                    keys.push(event);
                }
                other => keys.push(other),
            }
        }
        let mut started = 0_u16;
        for press in presses {
            let slot = press.slot;
            if self.join_arp_pool(layer_index, press, arp, now) {
                started |= 1 << slot;
            }
        }
        for (slot, id) in upcoming.into_iter().enumerate() {
            if let Some(id) = id.filter(|_| started >> slot & 1 == 0) {
                self.link_arp.pools[layer_index][slot].follow(id, arp, struck);
            }
        }
        for slot in 0..INSTRUMENT_COUNT {
            self.play_arp_turn(layer_index, slot, arp, now, &mut keys);
        }
        keys
    }

    /// Puts `press`'s key down in its instrument's pool at `now`, or presses a key already down
    /// there again in its place; true when it is the first key into an empty pool, which starts
    /// its pattern and clock.
    fn join_arp_pool(
        &mut self,
        layer_index: usize,
        press: KeyPress,
        arp: &NativeLinkArp,
        now: ArpTime,
    ) -> bool {
        let slot = usize::from(press.slot);
        let Some(pool) = self.link_arp.pools[layer_index].get_mut(slot) else {
            return false;
        };
        pool.close_windows(now);
        let until = match (now, press.arp_gap) {
            (ArpTime::At(at), Some(gap)) => Some(at + gap * u64::from(arp.gate_pct) / 100),
            _ => None,
        };
        let starts = pool.keys.is_empty();
        let same = |key: &PoolKey| {
            (key.press.pitch, key.press.sound.pad()) == (press.pitch, press.sound.pad())
        };
        match pool.keys.iter_mut().find(|key| same(key)) {
            Some(key) => *key = PoolKey { press, until },
            None => pool.keys.push(PoolKey { press, until }),
        }
        if starts {
            pool.place = 0;
            pool.rotation = 0;
            pool.next = Some(first_turn(arp, now));
            self.start_arp_pass(layer_index, slot, arp.mode, 0);
        }
        starts
    }

    /// Starts a new pass of the pool's pattern `steps` Rotating places on, Random drawing anew.
    fn start_arp_pass(&mut self, layer_index: usize, slot: usize, mode: ArpMode, steps: usize) {
        let seed = (mode == ArpMode::Random).then(|| {
            let seeded = self.layers[layer_index].link.seeded;
            let state = self.arp_random_state_mut(layer_index, seeded);
            *state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            *state
        });
        let pool = &mut self.link_arp.pools[layer_index][slot];
        pool.rotation = pool.rotation.wrapping_add(steps);
        if let Some(seed) = seed {
            pool.seed = seed;
        }
    }

    /// Plays the turn of the layer's pool for `slot` if it is due by `now`, into `out`: each of
    /// its notes pressed again at the layer's X/Y lanes, after its tile's filter controls.
    fn play_arp_turn(
        &mut self,
        layer_index: usize,
        slot: usize,
        arp: &NativeLinkArp,
        now: ArpTime,
        out: &mut Vec<KeyEvent>,
    ) {
        if self.link_arp.pools[layer_index][slot].keys.is_empty() {
            return;
        }
        let bpm = match now {
            ArpTime::At(_) => self.clock_bpm(),
            ArpTime::Stopped(_) => self.transport.bpm,
        };
        let struck = self.struck_keys();
        let pool = &mut self.link_arp.pools[layer_index][slot];
        // A pool on the other clock, as the transport started or stopped, starts on this one.
        let due = match pool.next.filter(|due| is_due(*due, now).is_some()) {
            Some(due) => due,
            None => *pool.next.insert(first_turn(arp, now)),
        };
        if is_due(due, now) != Some(true) {
            return;
        }
        pool.close_windows(due);
        if pool.keys.is_empty() {
            return;
        }
        pool.next = Some(turn_after(arp, due, now, bpm));
        let mut pattern = Pattern::of(&pool.keys, struck, pool.pass(arp));
        // A pass that played its last turn, or that keys leaving made shorter, starts anew.
        if pool.place >= pattern.turns() {
            self.start_arp_pass(layer_index, slot, arp.mode, 1);
            let pool = &mut self.link_arp.pools[layer_index][slot];
            pool.place = 0;
            pattern = Pattern::of(&pool.keys, struck, pool.pass(arp));
        }
        let pool = &mut self.link_arp.pools[layer_index][slot];
        let place = pool.place;
        pool.place += 1;
        let length_ms = (arp.speed.duration(bpm).as_secs_f64() * 1000.0 * f64::from(arp.gate_pct)
            / 100.0) as u32;
        let sense = &self.layers[layer_index].link;
        let keys = &self.link_arp.pools[layer_index][slot].keys;
        let mut controlled = Vec::new();
        for note in pattern.turn(place) {
            let key = &keys[note.key];
            let Some(mut press) = press_at_lanes(&key.press, &self.instruments, sense) else {
                continue;
            };
            if !controlled.contains(&note.key) {
                controlled.push(note.key);
                out.extend(lane_controls(&key.press, &self.instruments, sense));
            }
            press.holds = false;
            if !struck(&press) {
                press = octave_up(press, note.octave);
                press.length_ms = Some(length_ms.max(MIN_NOTE_DURATION_MS));
            }
            out.push(KeyEvent::Press(press));
        }
    }

    /// What the Arp strikes, never re-pitching it: a key on a Drum, Sampler or MIDI Drum slot,
    /// or a MIDI Drum's channel.
    fn struck_keys(&self) -> impl Fn(&KeyPress) -> bool + Copy {
        let slots = (0..INSTRUMENT_COUNT as u8)
            .filter(|slot| struck_slot(&self.instruments, *slot))
            .fold(0_u16, |slots, slot| slots | 1 << slot);
        let channels = super::midi_drum::midi_drum_channels(&self.instruments);
        move |press: &KeyPress| {
            slots & 1 << press.slot != 0
                || matches!(press.sound, Sound::Midi { channel, .. } if channels & 1 << channel != 0)
        }
    }
}

/// Whether `slot` plays struck keys: a Drum, Sampler or MIDI Drum.
fn struck_slot(instruments: &[super::NativeInstrumentSlot], slot: u8) -> bool {
    instruments
        .get(usize::from(slot))
        .is_some_and(|instrument| {
            matches!(
                instrument.kind,
                InstrumentType::Drum | InstrumentType::Sampler | InstrumentType::MidiDrum
            )
        })
}
