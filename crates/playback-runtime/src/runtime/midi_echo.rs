//! Note-ons and transport messages this runtime sent to MIDI out, so a device that echoes its
//! input cannot loop them back in through MIDI In as keyboard notes or a Start that restarts.

use super::{MidiControlChange, MidiNote, CHANNEL_PRESSURE, PITCH_BEND, POLY_PRESSURE};
use crate::protocol::HostMessage;
use std::time::{Duration, Instant};

/// For this long after this runtime plays a note-on of its own (a layer's note, a Keys press or a
/// Send MIDI copy) or a Start, Continue or Stop on MIDI out, an incoming note-on on that channel
/// and key, or the same transport message, is taken as its echo and dropped. Device echoes and
/// DAW thru arrive well within it.
const PLAYED_WINDOW: Duration = Duration::from_millis(250);

/// A note a keyboard's key played whose key is already up (its note-off came in) still takes its
/// echo until this long after it went out, so a tap shorter than the thru's round trip (a few ms to
/// about 20 ms) does not loop. It stays under the fastest musical repeat of a key, 32nds at
/// 240 BPM (31 ms), so a steady drum machine's next hit always plays.
const RELAYED_ECHO_WINDOW: Duration = Duration::from_millis(20);

/// Notes a keyboard plays on MIDI out are played by hand, so 64 hold many busy chords.
const RELAYED_NOTE_SLOTS: usize = 64;

const KEYS: usize = 16 * 128;
const CONTROL_KEYS: usize = 16 * CONTROLS_PER_CHANNEL;
/// The 128 controllers, then pitch bend and channel pressure.
const CONTROLS_PER_CHANNEL: usize = 130;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct SentMidiNotes {
    /// The wire instant of the latest note-on this runtime played itself, not at once for a MIDI
    /// In message, per channel and key.
    played: Box<[Option<Instant>]>,
    /// Each note a MIDI In message played on MIDI out at once, with the instant it goes on the
    /// wire, until its echo comes back; only until the played window after it went out, or, once
    /// the key-up of the key that played it has come in (`released`), until the relayed echo window
    /// after it went out.
    relayed: [Option<Relayed>; RELAYED_NOTE_SLOTS],
    next: usize,
    /// The wire instant of the latest Start, Continue and Stop this runtime sent.
    transport: [Option<Instant>; 3],
    /// The latest Control Changes, bends and pressures this runtime sent, per channel and
    /// controller, each with its value, until its echo comes back or its window ends.
    controls: Box<[SentControls]>,
}

/// How many sent values of a controller wait for their echo. A bend ramp or an LFO sends many
/// pitch bends within the echo window, so pitch bend keeps a deeper ring than the others, which
/// send a few at most; each ring is allocated by its first send.
const SENT_CONTROLS: usize = 4;
const SENT_BENDS: usize = 16;

#[derive(Clone, Debug, Default, PartialEq)]
struct SentControls {
    values: Vec<Option<SentControl>>,
    next: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct SentControl {
    value: u16,
    at: Instant,
    relayed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Relayed {
    note: MidiNote,
    /// The key that played it; None for a control.
    key: Option<(u8, u8)>,
    at: Instant,
    released: bool,
}

impl Default for SentMidiNotes {
    fn default() -> Self {
        Self {
            played: vec![None; KEYS].into_boxed_slice(),
            relayed: [None; RELAYED_NOTE_SLOTS],
            next: 0,
            transport: [None; 3],
            controls: vec![SentControls::default(); CONTROL_KEYS].into_boxed_slice(),
        }
    }
}

/// The MIDI In message being played: what goes to MIDI out for it is passed on, whatever note or
/// value it became on its way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum MidiInput {
    Key { channel: u8, note: u8 },
    Control,
}

impl MidiInput {
    pub(super) fn of(message: &HostMessage) -> Option<Self> {
        match *message {
            HostMessage::MidiNote { channel, note, .. } => Some(Self::Key { channel, note }),
            HostMessage::MidiControlChange { .. } => Some(Self::Control),
            _ => None,
        }
    }
}

fn key(note: MidiNote) -> usize {
    usize::from(note.channel & 0x0F) * 128 + usize::from(note.note & 0x7F)
}

fn cc_key(channel: u8, controller: u8) -> usize {
    usize::from(channel & 0x0F) * CONTROLS_PER_CHANNEL + usize::from(controller)
}

/// The slot of a Start, Continue or Stop byte.
fn transport_slot(byte: u8) -> Option<usize> {
    match byte {
        0xFA => Some(0),
        0xFB => Some(1),
        0xFC => Some(2),
        _ => None,
    }
}

/// What a control's echo must repeat: a pitch bend's 14 bits, else its value.
fn control_value(change: &MidiControlChange) -> u16 {
    if change.controller == PITCH_BEND {
        change.bend14()
    } else {
        u16::from(change.value)
    }
}

fn within_played_window(sent: Option<Instant>, now: Instant) -> bool {
    sent.is_some_and(|at| at.checked_add(PLAYED_WINDOW).is_none_or(|end| now <= end))
}

impl SentMidiNotes {
    /// Keeps `bytes` if it is a note-on or a control, sent at `at`; `input` is the MIDI In message
    /// that played it at once, if one did. Note-offs are never echoes: one that gets through
    /// releases only a key still held and cannot loop, while dropping one would hang a note the
    /// player really let go of.
    pub(super) fn remember(&mut self, bytes: &[u8], at: Instant, input: Option<MidiInput>) {
        if let [byte] = bytes {
            if let Some(slot) = transport_slot(*byte) {
                let sent = &mut self.transport[slot];
                *sent = Some(sent.map_or(at, |previous| previous.max(at)));
            }
            return;
        }
        if let Some(change) = MidiControlChange::parse(bytes) {
            if change.controller != POLY_PRESSURE {
                let sent = &mut self.controls[cc_key(change.channel, change.controller)];
                let depth = if change.controller == PITCH_BEND {
                    SENT_BENDS
                } else {
                    SENT_CONTROLS
                };
                sent.values.resize(depth, None);
                sent.values[sent.next] = Some(SentControl {
                    value: control_value(&change),
                    at,
                    relayed: input.is_some(),
                });
                sent.next = (sent.next + 1) % depth;
            }
            return;
        }
        let Some(note) = MidiNote::parse(bytes).filter(|note| note.velocity > 0) else {
            return;
        };
        if let Some(input) = input {
            self.relayed[self.next] = Some(Relayed {
                note,
                key: match input {
                    MidiInput::Key { channel, note } => Some((channel, note)),
                    MidiInput::Control => None,
                },
                at,
                released: false,
            });
            self.next = (self.next + 1) % RELAYED_NOTE_SLOTS;
        } else {
            let played = &mut self.played[key(note)];
            *played = Some(played.map_or(at, |previous| previous.max(at)));
        }
    }

    /// True when `note` is the echo of a note-on sent to MIDI out: any note-on on a channel and key
    /// this runtime played itself within the played window (one scheduled for later counts too), or
    /// one identical to a note a MIDI In message played, which it forgets, within the played window
    /// after the note went out, or only the relayed echo window once the key is up. An incoming
    /// note-off releases the note-ons that key played, so the player's next press of it plays once
    /// that shorter window has passed; a key let up without a note-off (CC 120, CC 123, Stop, a
    /// patch load) stops counting as an echo after the played window. A note-off leaves the
    /// runtime's own notes alone, as a device echoes a retrigger's note-off just before its
    /// note-on.
    pub(super) fn take_echo(&mut self, note: MidiNote, now: Instant) -> bool {
        if note.velocity == 0 {
            for relayed in self.relayed.iter_mut().flatten() {
                if relayed.key == Some((note.channel, note.note)) {
                    relayed.released = true;
                }
            }
            return false;
        }
        if within_played_window(self.played[key(note)], now) {
            return true;
        }
        let echoes = |relayed: &Relayed| {
            let window = if relayed.released {
                RELAYED_ECHO_WINDOW
            } else {
                PLAYED_WINDOW
            };
            relayed.note == note
                && relayed.at <= now
                && relayed.at.checked_add(window).is_none_or(|end| now <= end)
        };
        let Some(slot) = self
            .relayed
            .iter_mut()
            .find(|slot| slot.as_ref().is_some_and(echoes))
        else {
            return false;
        };
        *slot = None;
        true
    }

    /// True when a Control Change, pitch bend or channel pressure arrives with the value this
    /// runtime sent on that channel and controller within the played window (the relayed echo
    /// window for one passed on from MIDI In), which it forgets, so an echoed X/Y lane CC or bend
    /// cannot move a CC In target or bend a slot while a keyboard's own sweep, pedal tap or
    /// bend return, whose values differ from the echoes in flight, still gets through.
    pub(super) fn take_cc_echo(&mut self, change: &MidiControlChange, now: Instant) -> bool {
        if change.controller > CHANNEL_PRESSURE {
            return false;
        }
        let value = control_value(change);
        let sent = &mut self.controls[cc_key(change.channel, change.controller)];
        let Some(slot) = sent.values.iter_mut().find(|slot| {
            slot.is_some_and(|sent| {
                let window = if sent.relayed {
                    RELAYED_ECHO_WINDOW
                } else {
                    PLAYED_WINDOW
                };
                sent.value == value && sent.at.checked_add(window).is_none_or(|end| now <= end)
            })
        }) else {
            return false;
        };
        *slot = None;
        true
    }

    /// True when the Start, Continue or Stop `byte` arrives within the played window of the
    /// same message this runtime sent (one scheduled for later counts too), so an echoed Start
    /// cannot rewind and send Start again in an endless loop.
    pub(super) fn is_transport_echo(&self, byte: u8, now: Instant) -> bool {
        transport_slot(byte).is_some_and(|slot| within_played_window(self.transport[slot], now))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: Option<MidiInput> = Some(MidiInput::Key {
        channel: 0,
        note: 60,
    });
    const CONTROL: Option<MidiInput> = Some(MidiInput::Control);

    #[test]
    fn an_unreleased_relayed_note_is_an_echo_only_within_the_played_window() {
        let note = MidiNote {
            channel: 0,
            note: 60,
            velocity: 100,
        };
        let t0 = Instant::now();
        let one_ms = Duration::from_millis(1);
        for (sent_at, heard_at, echoes) in [
            (t0, t0 + Duration::from_millis(5), true),
            (t0, t0 + PLAYED_WINDOW, true),
            (t0, t0 + PLAYED_WINDOW + one_ms, false),
            (t0, t0 + Duration::from_millis(1_500), false),
            (t0 + one_ms, t0, false),
        ] {
            let mut sent = SentMidiNotes::default();
            sent.remember(&[0x90, 60, 100], sent_at, KEY);
            assert_eq!(
                sent.take_echo(note, heard_at),
                echoes,
                "sent {sent_at:?}, heard {heard_at:?}"
            );
        }
    }

    fn change(bytes: &[u8]) -> MidiControlChange {
        MidiControlChange::parse(bytes).unwrap()
    }

    #[test]
    fn a_sent_control_echoes_only_with_its_own_value_per_channel_and_poly_pressure_never_does() {
        let t0 = Instant::now();
        let mut sent = SentMidiNotes::default();
        for bytes in [
            &[0xE2, 5, 64][..],
            &[0xD2, 30],
            &[0xA2, 60, 30],
            &[0xB2, 0, 5],
        ] {
            sent.remember(bytes, t0, None);
        }
        let heard = t0 + Duration::from_millis(100);
        assert!(
            !sent.take_cc_echo(&change(&[0xE2, 6, 64]), heard),
            "another bend"
        );
        assert!(
            !sent.take_cc_echo(&change(&[0xE3, 5, 64]), heard),
            "another channel"
        );
        assert!(sent.take_cc_echo(&change(&[0xE2, 5, 64]), heard));
        assert!(
            !sent.take_cc_echo(&change(&[0xE2, 5, 64]), heard),
            "an echo counts once"
        );
        assert!(sent.take_cc_echo(&change(&[0xD2, 30]), heard));
        assert!(sent.take_cc_echo(&change(&[0xB2, 0, 5]), heard));
        assert!(!sent.take_cc_echo(&change(&[0xA2, 60, 30]), heard));
        sent.remember(&[0xB2, 1, 9], t0, None);
        let late = t0 + PLAYED_WINDOW + Duration::from_millis(1);
        assert!(!sent.take_cc_echo(&change(&[0xB2, 1, 9]), late));
    }

    #[test]
    fn a_passed_on_bend_sweep_and_a_quick_pedal_tap_get_through_with_only_their_echoes_dropped() {
        let t0 = Instant::now();
        let ms = Duration::from_millis;
        let mut sent = SentMidiNotes::default();
        let sweep = [[0xE0, 0, 70], [0xE0, 0, 75], [0xE0, 0, 80], [0xE0, 0, 64]];
        for (index, bytes) in sweep.iter().enumerate() {
            sent.remember(bytes, t0 + ms(index as u64 * 5), CONTROL);
        }
        sent.remember(&[0xB0, 64, 127], t0 + ms(20), CONTROL);
        sent.remember(&[0xB0, 64, 0], t0 + ms(30), CONTROL);
        for (index, bytes) in sweep.iter().enumerate() {
            let heard = t0 + ms(index as u64 * 5 + 8);
            assert!(sent.take_cc_echo(&change(bytes), heard), "echo {index}");
        }
        assert!(sent.take_cc_echo(&change(&[0xB0, 64, 127]), t0 + ms(25)));
        assert!(sent.take_cc_echo(&change(&[0xB0, 64, 0]), t0 + ms(35)));
        sent.remember(&[0xE0, 0, 90], t0 + ms(40), CONTROL);
        assert!(
            !sent.take_cc_echo(&change(&[0xE0, 0, 90]), t0 + ms(61)),
            "past the relayed echo window the player's own move plays"
        );
        assert!(!sent.take_cc_echo(&change(&[0xE0, 0, 100]), t0 + ms(45)));
    }

    #[test]
    fn a_bend_ramp_longer_than_the_other_controls_ring_still_drops_every_echo() {
        let t0 = Instant::now();
        let ms = Duration::from_millis;
        let mut sent = SentMidiNotes::default();
        for index in 0..12u8 {
            sent.remember(&[0xE0, index, 70], t0 + ms(u64::from(index)), None);
        }
        for index in 0..12u8 {
            let heard = t0 + ms(15);
            assert!(
                sent.take_cc_echo(&change(&[0xE0, index, 70]), heard),
                "bend {index}"
            );
        }
    }

    /// A key's note reaches MIDI out as its tile plays it, on another channel, note and velocity:
    /// its own release shortens the window its echo is taken in, another key's does not.
    #[test]
    fn a_note_is_released_by_the_key_that_played_it_whatever_note_it_became() {
        let up = |note| MidiNote {
            channel: 0,
            note,
            velocity: 0,
        };
        let echo = MidiNote {
            channel: 4,
            note: 63,
            velocity: 96,
        };
        let t0 = Instant::now();
        for (released, ms, echoes) in [(61, 100, true), (60, 15, true), (60, 25, false)] {
            let mut sent = SentMidiNotes::default();
            sent.remember(&[0x94, 63, 96], t0, KEY);
            assert!(!sent.take_echo(up(released), t0 + Duration::from_millis(2)));
            let heard = t0 + Duration::from_millis(ms);
            assert_eq!(sent.take_echo(echo, heard), echoes, "{released} {ms}");
        }
    }

    #[test]
    fn a_released_relayed_note_is_an_echo_only_within_the_relayed_echo_window() {
        let note = MidiNote {
            channel: 0,
            note: 60,
            velocity: 100,
        };
        let key_up = MidiNote {
            velocity: 0,
            ..note
        };
        let t0 = Instant::now();
        for (ms, echoes) in [(15, true), (25, false)] {
            let mut sent = SentMidiNotes::default();
            sent.remember(&[0x90, 60, 100], t0, KEY);
            assert!(!sent.take_echo(key_up, t0 + Duration::from_millis(2)));
            assert_eq!(sent.take_echo(note, t0 + Duration::from_millis(ms)), echoes);
        }
    }
}
