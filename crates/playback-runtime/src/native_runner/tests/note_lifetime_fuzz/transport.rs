//! Stop, Pause and Panic: what each lets go of and sends at that instant, time passing while
//! stopped or paused, a key let up then, and Play again.

use super::super::*;
use super::changes::CHANGED;
use super::Run;
use crate::native_runner::held_keys::KeyEvent;
use std::collections::BTreeSet;

/// How long the transport stays stopped or paused: two steps of 1/16.
const IDLE_PULSES: u32 = 12;

impl Run {
    /// Stop, from the button or, `midi`, as a MIDI Stop arriving at the runtime. Once accepted,
    /// no key stays held nor any live key down, the internal audio is silenced and All Notes Off
    /// goes to every MIDI channel that sounded since the last Stop, on the wire too. Time passes
    /// stopped, a keyboard key comes up, which strikes nothing, a Keys tile is pressed, and on
    /// Play only a Note Preview press still under its finger sounds.
    pub(super) fn stop(&mut self, at: &str, step: usize, midi: bool) {
        self.ensure_playing(at);
        let sounded = if self.runner.midi.enabled {
            self.runner.transport.midi_channels_sounded
        } else {
            0
        };
        let wired = self.wire.as_ref().map(|wire| wire.sent.len());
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
        if self.runner.transport.transport != RuntimeTransportState::Stopped {
            return;
        }
        self.counts.stops += 1;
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
        // A Keys tile pressed while stopped stays silent on Play; only a Note Preview press
        // still under its finger keeps sounding through it.
        let live_keys = &self.runner.live_keys;
        let pressed = (0..INSTRUMENT_COUNT as u8)
            .flat_map(|slot| {
                let keys = self.runner.held_keys.keys_of(slot);
                keys.into_iter().map(move |key| (slot, key))
            })
            .filter(|(slot, (pitch, sound, holds, (layer, _), _, _))| {
                *holds
                    && *layer == Some(0)
                    && !live_keys
                        .iter()
                        .any(|key| key.holds(*slot, *pitch, sound.pad()))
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
        self.input(at, json!({ "type": "button_s", "pressed": true }));
        if self.runner.transport.transport != RuntimeTransportState::Paused {
            return;
        }
        self.counts.pauses += 1;
        self.assert_rings(&format!("{at} Pause"), &rings);
        self.unsettle(true);
        self.idle(at);
        self.assert_rings(&format!("{at} Pause later"), &rings);
        let own = self.keys_only_held_by(channel, note);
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
        let before = self.fingerprints();
        self.change();
        self.unsettle_changed(&before);
        let messages = self.runner.messages_without_snapshot().unwrap();
        self.hear(at, &messages);
        let x = self.rng.below(8) as usize;
        self.set_tile(at, 0, x, true, self.step);
        self.counts.paused_edits += 1;
        self.input(at, json!({ "type": "button_s", "pressed": true }));
        self.check_keys(at, true);
    }

    /// Panic ends every key, and hands the host its Panic, which silences the internal audio and
    /// sends All Notes Off on every channel.
    pub(super) fn panic(&mut self, at: &str) {
        let action = crate::native_menu::PlatformAction::MidiPanic;
        // The menu hands the host the effect its action returns, with the next messages.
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
                    .map(move |(pitch, sound, ..)| (slot, pitch, sound.pad()))
            })
            .collect()
    }

    /// The held keys a live key down on a layer without an Arp holds, which ring through Pause,
    /// but for the live keys a drain still waiting for its layer's next step forgets, as Pause
    /// lands it: those of that layer and those releasing a key on a slot it drains; and but for
    /// those sharing a voice with a key the drain lets go.
    pub(super) fn ringing_keys(&self) -> BTreeSet<(u8, u8, Option<u8>)> {
        let runner = &self.runner;
        let pending = runner
            .layers
            .iter()
            .enumerate()
            .filter_map(|(layer, state)| Some((layer, state.pending_drain?)))
            .collect::<Vec<_>>();
        let forgotten = |layer: usize, releases: &[KeyEvent]| {
            pending.iter().any(|(drained, slots)| {
                *drained == layer
                    || releases.iter().any(|release| {
                        matches!(release, KeyEvent::Release { slot, .. } if slots >> slot & 1 == 1)
                    })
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
        let kept = |slot: u8, pitch: u8, pad: Option<u8>| {
            live.iter().any(|key| key.holds(slot, pitch, pad))
        };
        // Keys that share a voice end together, so a kept key sounding the voice of a key the
        // drain lets go, as Play Transpose may move one onto the other, ends with it.
        let ended = (0..INSTRUMENT_COUNT as u8)
            .flat_map(|slot| {
                let keys = runner.held_keys.keys_of(slot).into_iter();
                keys.filter(move |(pitch, sound, ..)| !kept(slot, *pitch, sound.pad()))
                    .map(|(_, sound, ..)| super::voice_name(&sound))
            })
            .collect::<BTreeSet<_>>();
        (0..INSTRUMENT_COUNT as u8)
            .flat_map(|slot| {
                let keys = runner.held_keys.keys_of(slot).into_iter();
                keys.filter(|(_, _, holds, ..)| *holds)
                    .map(move |(pitch, sound, ..)| (slot, pitch, sound))
            })
            .filter(|(slot, pitch, sound)| {
                kept(*slot, *pitch, sound.pad()) && !ended.contains(&super::voice_name(sound))
            })
            .map(|(slot, pitch, sound)| (slot, pitch, sound.pad()))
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
                own.holds(*slot, *pitch, *pad)
                    && runner
                        .live_keys
                        .iter()
                        .filter(|key| key.holds(*slot, *pitch, *pad))
                        .count()
                        == 1
            })
            .collect()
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
