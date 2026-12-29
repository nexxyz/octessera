//! The Link Arp: one pool per layer and instrument of the keys down right now, the layer's tiles
//! from their On to their Off, its live keys and its MIDI Notes In keys. With a Retrig each of an
//! event's earlier hits brings its key for the Arp Gate of the time to the next hit, and the last
//! one until the key's Off. The pool plays one turn at a time in Mode order, or Custom's steps
//! (see `link_arp_pattern`), every Arp Speed (see `link_arp_clock`). Keys joining or leaving keep
//! the pattern's place; it starts again from its first note only from a pool empty before what
//! lands. A pitched turn lasts the Gate of a turn;
//! a struck one (Drum, Sampler, MIDI Drum, or a MIDI Inst. on a MIDI Drum's channel) keeps its
//! own length, and its key's release still ends its hit. Each turn presses its key again at the layer's X/Y lanes as they are then.

use super::held_keys::KeyEvent;
use super::link_arp_clock::{first_turn, is_due, turn_after, turn_length, ArpTime};
use super::link_arp_order::{shift_key, Pattern, PatternNote};
use super::link_arp_pool::{LinkArpState, PassNotes};
use super::link_events::{LinkEvent, LinkPress, LinkRelease, PressSource};
use super::link_step_span::POSITIONS_PER_PULSE;
use super::live_keys::hold_arp_key;
use super::midi_drum::struck_slots;
use super::modulation::tile_routing::{lane_controls, press_at_lanes};
use super::modulation::RoutedMusicalEvents;
use super::player::Spares;
use super::{ArpMode, NativeLinkArp, NativeRunner, RuntimeTransportState};
use crate::protocol::MIN_NOTE_DURATION_MS;
use platform_core::INSTRUMENT_COUNT;

impl NativeRunner {
    pub(super) fn clear_all_link_arp_state(&mut self) {
        self.link_arp = LinkArpState::default();
    }

    pub(super) fn clear_link_arp_state_for_layer(&mut self, layer_index: usize) {
        if let Some(pools) = self.link_arp.pools.get_mut(layer_index) {
            *pools = Default::default();
        }
    }

    /// Empties the layer's Arp pools but for the live keys still down where `spares` leaves any,
    /// which go on arpeggiating.
    pub(super) fn drain_link_arp_pools(&mut self, layer_index: usize, spares: Spares) {
        if spares == Spares::Nothing {
            self.clear_link_arp_state_for_layer(layer_index);
            return;
        }
        let arp = self.layers[layer_index].link.arp;
        let struck = self.struck_keys();
        let Some(pools) = self.link_arp.pools.get_mut(layer_index) else {
            return;
        };
        for pool in pools.iter_mut() {
            let pass = pool.pass_notes(&arp, struck);
            pool.retain(|key| hold_arp_key(&self.live_keys, layer_index, &key.press));
            if let Some(pass) = pass {
                pool.follow(pass, &arp, struck);
            }
        }
    }

    /// Lets the layer's pools go of the keys `releases` name, playing nothing, as a drain that
    /// forgets another layer's live key does.
    pub(super) fn let_go_of_arp_keys(&mut self, layer_index: usize, releases: &[LinkRelease]) {
        let arp = self.layers[layer_index].link.arp;
        let struck = self.struck_keys();
        for release in releases {
            let slot = usize::from(release.key.slot);
            if let Some(pool) = self.link_arp.pools[layer_index].get_mut(slot) {
                let pass = pool.pass_notes(&arp, struck);
                pool.let_go(release.key.note, release.voice, release.finger);
                if let Some(pass) = pass {
                    pool.follow(pass, &arp, struck);
                }
            }
        }
    }

    /// Keeps the layer's keys still inside a Retrig window in their pools until their Offs, as
    /// when a step's flush drops the hits still to come, and brings back the keys of `returning`,
    /// hits it drops of events whose first hit landed, whose windows closed already; one coming
    /// back into an empty pool starts it as a key joining it at the step starting at `step` does.
    pub(super) fn hold_arp_windows(
        &mut self,
        layer_index: usize,
        returning: Vec<LinkPress>,
        step: Option<u64>,
    ) {
        for pool in &mut self.link_arp.pools[layer_index] {
            for key in pool.all_keys_mut() {
                key.until = None;
            }
        }
        let arp = self.layers[layer_index].link.arp;
        let struck = self.struck_keys();
        let now = self.arp_time(step);
        for press in returning {
            let slot = usize::from(press.key.slot);
            let Some(pool) = self.link_arp.pools[layer_index].get_mut(slot) else {
                continue;
            };
            if pool.keys.is_empty() {
                pool.join(press, &arp, None);
                self.start_arp_pool(layer_index, slot, &arp, now);
                continue;
            }
            let pass = pool.pass_notes(&arp, struck);
            pool.join(press, &arp, None);
            if let Some(pass) = pass {
                pool.follow(pass, &arp, struck);
            }
        }
    }

    /// Takes every key `drops` names out of every pool, keeping each pattern's place as a
    /// release does.
    pub(super) fn drop_arp_notes(&mut self, drops: impl Fn(&LinkPress) -> bool) {
        let struck = self.struck_keys();
        for (layer, pools) in self.link_arp.pools.iter_mut().enumerate() {
            let arp = self.layers[layer].link.arp;
            for pool in pools.iter_mut() {
                #[cfg(test)]
                for key in pool.keys.iter().chain(&pool.covered) {
                    if drops(&key.press) {
                        pool.dropped_log.push(key.id());
                    }
                }
                let pass = pool.pass_notes(&arp, struck);
                pool.retain(|key| !drops(&key.press));
                if let Some(pass) = pass {
                    pool.follow(pass, &arp, struck);
                }
            }
        }
    }

    /// Keeps of every pool only the keys `keeps` names by layer, as Stop, Pause and Play from
    /// Stopped keep the live keys down; their turns start again on the other clock at the next
    /// pulse or tick, but at Pause a turn due on the warped clock falls as far from now as it
    /// was, at the clock's tempo. Since the Retrig hits still to come go with the queues, each
    /// kept key stays until its Off.
    pub(super) fn keep_arp_keys(&mut self, keeps: impl Fn(usize, &LinkPress) -> bool) {
        let struck = self.struck_keys();
        let paused = self.transport.transport == RuntimeTransportState::Paused;
        let place = self.transport.swung_ppqn_pulse * POSITIONS_PER_PULSE;
        let now = self.display.transients.now();
        let bpm = self.clock_bpm();
        for (layer, pools) in self.link_arp.pools.iter_mut().enumerate() {
            let arp = self.layers[layer].link.arp;
            for pool in pools.iter_mut() {
                let pass = pool.pass_notes(&arp, struck);
                pool.retain(|key| keeps(layer, &key.press));
                if let Some(pass) = pass {
                    pool.follow(pass, &arp, struck);
                }
                for key in pool.all_keys_mut() {
                    key.until = None;
                }
                pool.next = match pool.next {
                    Some(ArpTime::At(next)) if paused => {
                        let turns =
                            next.saturating_sub(place) as f64 / arp.speed.positions() as f64;
                        Some(ArpTime::Stopped(
                            now + arp.speed.duration(bpm).mul_f64(turns),
                        ))
                    }
                    _ => None,
                };
            }
        }
    }

    /// What the layer plays of the presses and releases `landed` at `now` (None off the warped
    /// clock), with its pools' turns due by then. While its Arp is on, each release lets its key
    /// go from its instrument's pool first, a struck key's release going on to end its hit unless
    /// another holder keeps that key down, then each press joins its pool, and the pools play their
    /// turns due.
    pub(super) fn play_through_arp(
        &mut self,
        layer_index: usize,
        landed: Vec<LinkEvent>,
        now: Option<u64>,
    ) -> RoutedMusicalEvents {
        let arp = self.layers[layer_index].link.arp;
        let mut keys = Vec::new();
        if arp.mode == ArpMode::None {
            // `extend` leaves room for the tick's `NextTick`, which `collect` would not.
            keys.extend(landed.into_iter().map(KeyEvent::from));
        } else {
            keys = self.arpeggiate(layer_index, landed, &arp, self.arp_time(now));
        }
        crate::pulse_stage_profile::lap(crate::pulse_stage_profile::PulseStage::Arp);
        RoutedMusicalEvents {
            keys,
            ..RoutedMusicalEvents::default()
        }
    }

    fn arpeggiate(
        &mut self,
        layer_index: usize,
        landed: Vec<LinkEvent>,
        arp: &NativeLinkArp,
        now: Option<ArpTime>,
    ) -> Vec<KeyEvent> {
        let struck = self.struck_keys();
        let struck_slots = struck_slots(&self.instruments);
        // Only a pool empty before what lands starts again; one emptied and filled at one instant,
        // as a Retrig window closing just as its key's next hit lands, keeps its place, even when
        // later hits land with that one.
        let empty = (0..INSTRUMENT_COUNT)
            .filter(|slot| {
                let joins = first_hit(&landed, *slot).or(now);
                !self.link_arp.pools[layer_index][*slot].holds_keys_at(joins)
            })
            .fold(0_u16, |empty, slot| empty | 1 << slot);
        if let Some(now) = now {
            for pool in &mut self.link_arp.pools[layer_index] {
                pool.close_windows(now, arp, struck);
            }
        }
        let touched = landed.iter().fold(0_u16, |touched, event| match event {
            LinkEvent::Press(press) => touched | 1 << press.key.slot,
            LinkEvent::Release(release) => touched | 1 << release.key.slot,
            LinkEvent::Control(..) => touched,
        });
        let pools = &mut self.link_arp.pools[layer_index];
        let passes: [Option<PassNotes>; INSTRUMENT_COUNT] = std::array::from_fn(|slot| {
            (touched >> slot & 1 == 1)
                .then(|| pools[slot].pass_notes(arp, struck))
                .flatten()
        });
        let mut keys = Vec::with_capacity(landed.len());
        let mut started = 0_u16;
        for event in landed {
            let pools = &mut self.link_arp.pools[layer_index];
            match event {
                LinkEvent::Press(press) => {
                    let slot = usize::from(press.key.slot);
                    let Some(pool) = pools.get_mut(slot) else {
                        continue;
                    };
                    pool.join(press, arp, now);
                    if empty >> slot & 1 == 1 && started >> slot & 1 == 0 {
                        started |= 1 << slot;
                        self.start_arp_pool(layer_index, slot, arp, now);
                    }
                }
                LinkEvent::Release(release) => {
                    let (slot, note) = (release.key.slot, release.key.note);
                    let pool = pools.get_mut(usize::from(slot));
                    let (was_struck, still_down) = pool.map_or((false, false), |pool| {
                        let was_struck = pool.let_go(note, release.voice, release.finger);
                        (was_struck, pool.holds(note, release.voice))
                    });
                    if (was_struck || struck_slots >> slot & 1 == 1) && !still_down {
                        keys.push(release.into());
                    }
                }
                control => keys.push(control.into()),
            }
        }
        for (slot, pass) in passes.into_iter().enumerate() {
            if let Some(pass) = pass.filter(|_| started >> slot & 1 == 0) {
                self.link_arp.pools[layer_index][slot].follow(pass, arp, struck);
            }
        }
        if let Some(now) = now {
            for slot in 0..INSTRUMENT_COUNT {
                self.play_arp_turn(layer_index, slot, arp, now, struck, &mut keys);
            }
        }
        keys
    }

    /// Starts the pattern and clock of a pool its first key went into at `now`; while an external
    /// Start waits, the clock starts at its first pulse.
    fn start_arp_pool(
        &mut self,
        layer_index: usize,
        slot: usize,
        arp: &NativeLinkArp,
        now: Option<ArpTime>,
    ) {
        let pool = &mut self.link_arp.pools[layer_index][slot];
        pool.place = 0;
        pool.last = None;
        pool.played = None;
        pool.turned = false;
        pool.step = None;
        pool.rotation = 0;
        match now {
            Some(now) => pool.clock(arp, first_turn(arp, now)),
            None => pool.next = None,
        }
        self.start_arp_pass(layer_index, slot, arp.mode, 0);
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
        struck: impl Fn(u8) -> bool + Copy,
        out: &mut Vec<KeyEvent>,
    ) {
        if self.link_arp.pools[layer_index][slot].keys.is_empty() {
            return;
        }
        let bpm = self.clock_bpm();
        let pool = &mut self.link_arp.pools[layer_index][slot];
        pool.retime(arp, now, bpm);
        // A pool on the other clock, as the transport started or stopped, starts on this one.
        let due = match pool.next.filter(|due| is_due(*due, now).is_some()) {
            Some(due) => due,
            None => {
                pool.clock(arp, first_turn(arp, now));
                first_turn(arp, now)
            }
        };
        if is_due(due, now) != Some(true) {
            return;
        }
        pool.close_windows(due, arp, struck);
        if pool.keys.is_empty() {
            return;
        }
        pool.clock(arp, turn_after(arp, due, now, bpm));
        let played = if arp.mode == ArpMode::Custom {
            Turn::Custom(self.custom_arp_turn(layer_index, slot, &arp.pattern))
        } else {
            let (pattern, place) = self.pattern_turn(layer_index, slot, arp, struck);
            Turn::Pattern(pattern, place)
        };
        let swing = match due {
            ArpTime::At(at) => self.swing_at(at),
            ArpTime::Stopped(_) => self.transport.applied_swing,
        };
        let turn = turn_length(arp, due, swing, bpm);
        let length_ms = (turn.as_secs_f64() * 1000.0 * f64::from(arp.gate_pct) / 100.0) as u32;
        let transpose_offset = self.play_transpose_offset_for_layer(layer_index);
        let sense = &self.layers[layer_index].link;
        let keys = &self.link_arp.pools[layer_index][slot].keys;
        let notes = match &played {
            Turn::Pattern(pattern, place) => pattern.turn(*place),
            Turn::Custom(note) => note.as_slice(),
        };
        let mut struck_turn = false;
        for note in notes {
            let key = &keys[note.key];
            let again = match key.press.source {
                PressSource::Keyboard(velocity) => {
                    self.keyboard_press_now(&key.press.key, velocity, transpose_offset, sense)
                }
                _ => press_at_lanes(&key.press, &self.instruments, sense, transpose_offset),
            };
            let Some((mut press, mut sound)) = again else {
                continue;
            };
            let controls = lane_controls(&key.press, &self.instruments, sense);
            out.extend(controls.map(KeyEvent::from));
            press.holds = false;
            if struck(press.slot) {
                struck_turn = true;
            } else {
                shift_key((&mut press, &mut sound), note.shift);
                press.length_ms = Some(length_ms.max(MIN_NOTE_DURATION_MS));
            }
            out.push(KeyEvent::Press(press, sound));
        }
        if struck_turn {
            let keys = &mut self.link_arp.pools[layer_index][slot].keys;
            for note in notes {
                if let Some(key) = keys.get_mut(note.key) {
                    key.struck = true;
                }
            }
        }
        if let Turn::Pattern(pattern, _) = played {
            self.link_arp.pools[layer_index][slot].put_back(pattern);
        }
    }

    /// The pool's pattern for its next turn and that turn's place in it, which goes on to the
    /// next: a pass that played its last turn, or that keys leaving made shorter, starts anew;
    /// Bounce turns at a new bottom rather than play the note it played last again.
    fn pattern_turn(
        &mut self,
        layer_index: usize,
        slot: usize,
        arp: &NativeLinkArp,
        struck: impl Fn(u8) -> bool + Copy,
    ) -> (Pattern, usize) {
        let pool = &mut self.link_arp.pools[layer_index][slot];
        let mut pattern = pool.pattern(arp, struck);
        if pool.place >= pattern.turns() {
            pool.put_back(pattern);
            self.start_arp_pass(layer_index, slot, arp.mode, 1);
            let pool = &mut self.link_arp.pools[layer_index][slot];
            pattern = pool.pattern(arp, struck);
            let repeats = pool.last.is_some() && pattern.id_at(&pool.keys, 0) == pool.last;
            pool.place = usize::from(arp.mode == ArpMode::Bounce && repeats && pattern.turns() > 1);
            pool.turned = false;
        }
        let pool = &mut self.link_arp.pools[layer_index][slot];
        let place = pool.place;
        pool.place += 1;
        pool.last = pattern.id_at(&pool.keys, place);
        pool.played = pattern.rank_at(&pool.keys, place);
        pool.turned |= arp.mode == ArpMode::Bounce && 2 * place >= pattern.turns();
        pool.step = None;
        (pattern, place)
    }

    /// What the Arp strikes, never re-pitching it: a key on a struck slot.
    pub(super) fn struck_keys(&self) -> impl Fn(u8) -> bool + Copy {
        let slots = struck_slots(&self.instruments);
        move |slot: u8| slots & 1 << slot != 0
    }
}

/// What a turn plays: a place in the pool's Mode pattern, or a Custom step's note, None on a rest.
enum Turn {
    Pattern(Pattern, usize),
    Custom(Option<PatternNote>),
}

/// Where the first of `landed`'s Retrig hits on `slot` was due.
fn first_hit(landed: &[LinkEvent], slot: usize) -> Option<ArpTime> {
    landed
        .iter()
        .filter_map(LinkEvent::press)
        .filter(|press| usize::from(press.key.slot) == slot)
        .filter_map(|press| press.arp_gap.and_then(|hit| hit.at))
        .min()
        .map(ArpTime::At)
}
