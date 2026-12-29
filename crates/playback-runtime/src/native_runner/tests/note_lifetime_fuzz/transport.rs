//! Stop, Pause and Panic: what each lets go of and sends at that instant, time passing while
//! stopped or paused, a key let up then, and Play again.

use super::super::*;
use super::bends::sends_midi_bend;
use super::changes::CHANGED;
use super::setup::WANDERER_SLOT;
use super::Run;
use crate::native_runner::link_events::LinkRelease;
use std::collections::BTreeSet;

/// How long the transport stays stopped or paused: two steps of 1/16.
const IDLE_PULSES: u32 = 12;

impl Run {
    /// Stop, from the button or, `midi`, as a MIDI Stop arriving at the runtime. Once accepted,
    /// no key stays held nor any live key down, the internal audio is silenced and All Notes Off
    /// goes to every MIDI channel that sounded since the last Stop, on the wire too. Time passes
    /// stopped, a keyboard key comes up, which strikes nothing, a Keys tile is pressed, and on
    /// Play only a Note Preview press still under its finger sounds. A MIDI Stop on the wire
    /// comes once the echo window of Octessera's own Stop has passed, so every Stop lands and
    /// ends the notes the wanderer's taps left on the MIDI Inst.
    pub(super) fn stop(&mut self, at: &str, step: usize, midi: bool) {
        self.ensure_playing(at);
        let mut waited = 0;
        while midi && self.wire.as_ref().is_some_and(|wire| wire.echoes(0xFC)) {
            assert!(waited < 1000, "{at}: the echo window never passed");
            self.pulse(&format!("{at}echo{waited}"));
            waited += 1;
        }
        self.bend_a_row(at);
        self.bend_the_lane(at, step);
        let midi_lane_bent = self.bend_the_midi_lane(at, step);
        let (bends, lane_bent) = self.own_bends_after_stop();
        let midi_bends = self.sinks.bends.midi_bends();
        let wired = self.wire.as_ref().map(|wire| wire.sent.len());
        let sounded = if self.runner.midi.enabled {
            self.runner.transport.midi_channels_sounded
        } else {
            0
        };
        let messages = match (&mut self.wire, midi) {
            (Some(wire), true) => {
                let messages = wire.midi_realtime(&mut self.runner, 0xFC);
                self.hear_unwired(at, &messages);
                messages
            }
            (_, true) => self.runner.send(HostMessage::MidiRealtimeStop).unwrap(),
            (_, false) => self.runner.send(HostMessage::TransportStop).unwrap(),
        };
        if self.wire.is_none() || !midi {
            self.hear(at, &messages);
        }
        assert_eq!(
            self.runner.transport.transport,
            RuntimeTransportState::Stopped,
            "{at}: Stop does not land"
        );
        self.counts.stops += 1;
        self.counts.lane_stops += usize::from(lane_bent);
        self.counts.midi_lane_stops += usize::from(midi_lane_bent);
        assert_eq!(
            self.sinks.bends.midi_bends(),
            midi_bends,
            "{at}: Stop leaves a MIDI Inst. at the bend its lane held"
        );
        // The runner's MIDI out carries the MIDI Inst.'s bends only; a Send MIDI copy's bend
        // leaves through the engine's copy, so on a channel the two share only the copy moves.
        assert!(
            !messages.iter().any(sends_midi_bend),
            "{at}: Stop sends a MIDI Inst. bend, where a MIDI Inst. keeps its lane bend"
        );
        assert_eq!(
            self.engine_bends(),
            bends,
            "{at}: Stop leaves each engine slot and its Send MIDI copy at its own bend"
        );
        self.point_the_wanderer(at, WANDERER_SLOT);
        self.assert_after_stop(at, &messages, sounded);
        self.unsettle(true);
        self.idle(at);
        if let (Some(wire), Some(from)) = (&self.wire, wired) {
            let missing = sounded & !wire.all_notes_off_since(from);
            assert!(
                missing == 0,
                "{at}: Stop leaves no All Notes Off on the wire on channels {missing:#06x}"
            );
            self.counts.wired_stops += usize::from(sounded != 0);
        }
        for (channel, note) in self.keyboard.clone() {
            self.notes_in(at, channel, note, 0);
        }
        let held = self.holding_keys();
        assert!(
            held.is_empty(),
            "{at}: keys let up while stopped hold {held:?}"
        );
        let x = self.rng.below(8) as usize;
        self.set_tile(at, 0, x, true, step);
        self.input(at, json!({ "type": "button_s", "pressed": true }));
        // A Keys tile pressed while stopped stays silent on Play, unless the scan line starts on
        // it, which plays it in its lane; only a Note Preview press still under its finger keeps
        // sounding through it.
        let layer = &self.runner.layers[0];
        let (link, line) = (&layer.link, layer.engine.playing_scan_line());
        let line = line.filter(|tile| self.lit[0][*tile]);
        let strategy = scan_line_strategy(
            link.scan_axis,
            link.scan_direction,
            link.scan_sections,
            link.scan_mapping,
        );
        let started = line
            .map(|tile| {
                let (x, y) = (tile % GRID_WIDTH, tile / GRID_WIDTH);
                platform_core::scan_line_position(GRID_WIDTH, GRID_HEIGHT, x, y, &strategy) as u8
            })
            .collect::<Vec<_>>();
        let live_keys = &self.runner.live_keys;
        let pressed = (0..INSTRUMENT_COUNT as u8)
            .flat_map(|slot| {
                let keys = self.runner.held_keys.keys_of(slot);
                keys.into_iter().map(move |key| (slot, key))
            })
            .filter(|(slot, (pitch, sound, holds, (layer, lane), _, _))| {
                *holds
                    && *layer == Some(0)
                    && !lane.is_some_and(|lane| started.contains(&lane))
                    && !live_keys.iter().any(|key| {
                        key.holds(&self.runner.instruments, (*slot, *pitch, sound.pad_voice()))
                    })
            })
            .collect::<Vec<_>>();
        assert!(pressed.is_empty(), "{at}: Play sounds {pressed:?}");
    }

    /// Pause with a keyboard key down: it rings out, keeping exactly the keys a live key down on
    /// a layer without an Arp holds, also while time passes paused; the key's key-up then lets
    /// go of the keys only it held, a change and a Keys tile press land at rest, and Play
    /// resumes.
    pub(super) fn pause(&mut self, at: &str) {
        self.ensure_playing(at);
        let channel = CHANGED[self.rng.below(CHANGED.len() as u64) as usize] as u8;
        let note = 48 + self.rng.below(24) as u8;
        self.notes_in(at, channel, note, 100);
        let rings = self.ringing_keys();
        let (kept, ended) = self.paused_voices(&rings);
        let arps = self.arp_voices();
        let from = self.sinks.started.len();
        self.input(at, json!({ "type": "button_s", "pressed": true }));
        if self.runner.transport.transport != RuntimeTransportState::Paused {
            return;
        }
        self.counts.pauses += 1;
        self.assert_rings(&format!("{at} Pause"), &rings);
        self.assert_rings_out(&format!("{at} Pause"), (from, &arps), &kept, &ended);
        self.unsettle(true);
        self.idle(at);
        self.assert_rings(&format!("{at} Pause later"), &rings);
        self.assert_rings_out(&format!("{at} Pause later"), (from, &arps), &kept, &ended);
        let own = self.keys_only_held_by(channel, note);
        let others = self.voices_of(|key| !own.contains(key));
        let own_voices = self.voices_of(|key| own.contains(key));
        let arps = self.arp_voices();
        let from = self.sinks.started.len();
        self.notes_in(at, channel, note, 0);
        let held = self.holding_keys();
        let kept = own
            .iter()
            .filter(|key| held.contains(key))
            .collect::<Vec<_>>();
        assert!(
            kept.is_empty(),
            "{at}: a keyboard key let up while paused leaves {kept:?} held"
        );
        let ended = own_voices.difference(&others).cloned().collect();
        let none = BTreeSet::new();
        self.assert_rings_out(&format!("{at} key-up"), (from, &arps), &none, &ended);
        let before = self.fingerprints();
        self.change();
        self.unsettle_changed(&before);
        let messages = self.runner.messages_without_snapshot().unwrap();
        self.hear(at, &messages);
        let x = self.rng.below(8) as usize;
        self.set_tile(at, 0, x, true, self.step);
        self.counts.paused_edits += 1;
        self.turn_pages(at, self.step);
        self.check_keys(at, true);
        self.input(at, json!({ "type": "button_s", "pressed": true }));
        self.check_keys(at, true);
    }

    /// Panic ends every key, and hands the host its Panic, which silences the internal audio and
    /// sends All Notes Off on every channel.
    pub(super) fn panic(&mut self, at: &str) {
        self.bend_a_row(at);
        let action = crate::native_menu::PlatformAction::MidiPanic;
        // The menu hands the host the effect its action returns, with the next messages.
        self.runner.catch_up_menu();
        if let Some(effect) = self.runner.execute_platform_action(action).unwrap() {
            self.runner.outbox.push_platform_effect(effect);
        }
        let held = self.holding_keys();
        assert!(held.is_empty(), "{at}: Panic leaves {held:?} held");
        self.unsettle(true);
        let messages = self.runner.messages_without_snapshot().unwrap();
        let panics = messages.iter().any(|message| {
            matches!(message, RunnerMessage::PlatformEffects { effects }
                if effects.contains(&RuntimePlatformEffect::MidiPanic))
        });
        assert!(panics, "{at}: Panic hands the host no Panic");
        self.hear(at, &messages);
        self.sinks.bends.assert_at_rest(at);
    }

    /// Two steps' time passing with the transport stopped or paused: an external master keeps
    /// sending its clocks, and the runtime runs.
    fn idle(&mut self, at: &str) {
        let at = format!("{at}~");
        if self.external {
            for _ in 0..IDLE_PULSES {
                self.pulse(&at);
            }
            return;
        }
        let length = self.pulse * IDLE_PULSES;
        self.clock += length;
        self.runner.test_set_display_time(self.clock);
        if let Some(wire) = &mut self.wire {
            let messages = wire.idle(&mut self.runner, length);
            self.hear_unwired(&at, &messages);
        }
    }

    /// Play, unless already playing, so a Stop or Pause always takes.
    pub(super) fn ensure_playing(&mut self, at: &str) {
        if self.runner.transport.transport != RuntimeTransportState::Playing {
            self.input(at, json!({ "type": "button_s", "pressed": true }));
        }
    }

    /// Every key held down, as (slot, pitch, pad).
    pub(super) fn holding_keys(&self) -> Vec<(u8, u8, Option<u8>)> {
        (0..INSTRUMENT_COUNT as u8)
            .flat_map(|slot| {
                let keys = self.runner.held_keys.keys_of(slot).into_iter();
                keys.filter(|(_, _, holds, ..)| *holds)
                    .map(move |(pitch, sound, ..)| (slot, pitch, sound.pad_voice()))
            })
            .collect()
    }

    /// The held keys a live key down on a layer without an Arp holds, which ring through Pause,
    /// but for the live keys a drain still waiting for its layer's next step forgets, as Pause
    /// lands it: those of that layer and those releasing a key on a slot it drains. A key the
    /// drain lets go on a ringing key's voice is only forgotten, so the voice rings on.
    pub(super) fn ringing_keys(&self) -> BTreeSet<(u8, u8, Option<u8>)> {
        let runner = &self.runner;
        let pending = runner
            .layers
            .iter()
            .enumerate()
            .filter_map(|(layer, state)| Some((layer, state.pending_drain?)))
            .collect::<Vec<_>>();
        let forgotten = |layer: usize, releases: &[LinkRelease]| {
            pending.iter().any(|(drained, slots)| {
                *drained == layer
                    || (releases.iter()).any(|release| slots >> release.key.slot & 1 == 1)
            })
        };
        let live = runner
            .live_keys
            .iter()
            .zip(runner.live_key_releases())
            .filter(|(key, (layer, releases))| {
                runner.layers[key.layer].link.arp.mode == ArpMode::None
                    && !forgotten(*layer, releases)
            })
            .map(|(key, _)| key)
            .collect::<Vec<_>>();
        self.holding_keys()
            .into_iter()
            .filter(|(slot, pitch, pad)| {
                live.iter()
                    .any(|key| key.holds(&runner.instruments, (*slot, *pitch, *pad)))
            })
            .collect()
    }

    /// The held keys the keyboard key `note` on `channel` holds and no other live key does.
    fn keys_only_held_by(&self, channel: u8, note: u8) -> Vec<(u8, u8, Option<u8>)> {
        let runner = &self.runner;
        let keyboard = crate::native_runner::live_keys::LiveFinger::Note(note);
        let mut keys = runner.live_keys.iter().zip(runner.live_key_fingers());
        let Some((own, _)) =
            keys.find(|(_, (layer, finger))| *layer == usize::from(channel) && *finger == keyboard)
        else {
            return Vec::new();
        };
        self.holding_keys()
            .into_iter()
            .filter(|(slot, pitch, pad)| {
                own.holds(&runner.instruments, (*slot, *pitch, *pad))
                    && runner
                        .live_keys
                        .iter()
                        .filter(|key| key.holds(&runner.instruments, (*slot, *pitch, *pad)))
                        .count()
                        == 1
            })
            .collect()
    }

    /// The voices the held keys sound before Pause: the held notes of `rings` sounding now, which
    /// ring on, and the voices only the other keys sound, which Pause ends.
    fn paused_voices(
        &self,
        rings: &BTreeSet<(u8, u8, Option<u8>)>,
    ) -> (BTreeSet<String>, BTreeSet<String>) {
        let kept = self.voices_of(|key| rings.contains(key));
        let ended = self.voices_of(|key| !rings.contains(key));
        let ringing = kept
            .difference(&ended)
            .filter(|voice| self.sinks.open_count(voice) > 0)
            .cloned()
            .collect();
        (ringing, ended.difference(&kept).cloned().collect())
    }

    /// The voices the held keys `keys` picks sound.
    fn voices_of(&self, keys: impl Fn(&(u8, u8, Option<u8>)) -> bool) -> BTreeSet<String> {
        (0..INSTRUMENT_COUNT as u8)
            .flat_map(|slot| {
                let held = self.runner.held_keys.keys_of(slot).into_iter();
                held.filter(|(_, _, holds, ..)| *holds)
                    .map(move |(pitch, sound, ..)| ((slot, pitch, sound.pad_voice()), sound))
            })
            .filter(|(key, _)| keys(key))
            .map(|(_, sound)| super::voice_name(&sound))
            .collect()
    }

    /// The lanes an Arp's turns sound on while paused, as voice name prefixes: those of the slots
    /// a layer whose Arp is on plays with a live key down, and their MIDI channel. Send MIDI
    /// copies leave through the runtime, not the runner's MIDI out the sinks hear.
    fn arp_voices(&self) -> Vec<String> {
        let runner = &self.runner;
        let mut lanes = Vec::new();
        for (layer, _) in runner.live_key_fingers() {
            let link = &runner.layers[layer].link;
            if link.arp.mode == ArpMode::None {
                continue;
            }
            for slot in [link.live_slot, link.activate.slot] {
                lanes.extend([format!("a{slot}."), format!("t{slot}.")]);
                let instrument = runner.instruments.get(slot);
                let channel = instrument.and_then(|instrument| instrument.midi_output_channel());
                lanes.extend(channel.map(|channel| format!("m{channel}.")));
            }
        }
        lanes
    }

    /// What went out since the sinks' start `from` while paused: no voice started but an Arp's
    /// turn on a lane in `arps`, every voice in `ended` has no held note sounding, and every
    /// voice in `kept` still sounds one.
    fn assert_rings_out(
        &self,
        at: &str,
        (from, arps): (usize, &[String]),
        kept: &BTreeSet<String>,
        ended: &BTreeSet<String>,
    ) {
        let started = self.sinks.started[from..]
            .iter()
            .filter(|voice| !arps.iter().any(|lane| voice.starts_with(lane.as_str())))
            .collect::<Vec<_>>();
        assert!(started.is_empty(), "{at}: paused, {started:?} start");
        let sounding = ended
            .iter()
            .filter(|voice| self.sinks.open_count(voice) > 0)
            .collect::<Vec<_>>();
        assert!(
            sounding.is_empty(),
            "{at}: paused, {sounding:?} sound on, which no live key holds"
        );
        let cut = kept
            .iter()
            .filter(|voice| self.sinks.open_count(voice) == 0)
            .collect::<Vec<_>>();
        assert!(
            cut.is_empty(),
            "{at}: paused, {cut:?} end, which live keys hold"
        );
    }

    /// Stop cuts: no key stays held, nor any live key down, a finger's or a keyboard's; and
    /// what it sends at that instant silences the internal audio and sends All Notes Off on
    /// every channel in `sounded`.
    fn assert_after_stop(&self, at: &str, messages: &[RunnerMessage], sounded: u16) {
        let held = self.holding_keys();
        let live = self.runner.live_key_fingers().collect::<Vec<_>>();
        assert!(
            held.is_empty() && live.is_empty(),
            "{at}: Stop leaves {held:?} held and live keys {live:?} down"
        );
        let silenced = messages
            .iter()
            .any(|message| matches!(message, RunnerMessage::SilenceInternalAudio));
        let all_notes_off = messages
            .iter()
            .flat_map(|message| match message {
                RunnerMessage::MidiEvents { events } => &events[..],
                _ => &[],
            })
            .fold(0_u16, |channels, event| match *event {
                MusicalEvent::Cc {
                    channel,
                    controller: 123,
                    ..
                } => channels | 1 << (channel & 15),
                _ => channels,
            });
        let missing = sounded & !all_notes_off;
        assert!(
            silenced && missing == 0,
            "{at}: Stop silences the internal audio: {silenced}, and leaves no All Notes Off on \
             channels {missing:#06x}"
        );
    }

    /// Pause, and a rewind that keeps the live keys, ring out: the keys still held are exactly
    /// `rings`, those a live key down on a layer without an Arp held before it.
    pub(super) fn assert_rings(&self, at: &str, rings: &BTreeSet<(u8, u8, Option<u8>)>) {
        let held = self.holding_keys().into_iter().collect::<BTreeSet<_>>();
        let kept = held.difference(rings).collect::<Vec<_>>();
        let cut = rings.difference(&held).collect::<Vec<_>>();
        assert!(
            kept.is_empty() && cut.is_empty(),
            "{at}: {kept:?} left held and {cut:?} cut, which live keys hold"
        );
    }
}
