//! The MIDI sender's queue: each message waits for its time, and an untimed one waits behind a
//! stamped one of its stream that is not due yet; a flush keeps the note-offs.

use std::cmp::{Ordering, Reverse};
use std::collections::BinaryHeap;
use std::time::Instant;

/// A message waiting for its time: when it is due, its arrival number, whether it came untimed
/// and only waits behind stamped messages of its stream, and its bytes. Messages leave in time
/// order, those due together in arrival order.
struct Waiting {
    at: Instant,
    seq: u64,
    untimed: bool,
    bytes: Vec<u8>,
}

impl PartialEq for Waiting {
    fn eq(&self, other: &Self) -> bool {
        (self.at, self.seq) == (other.at, other.seq)
    }
}

impl Eq for Waiting {}

impl PartialOrd for Waiting {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Waiting {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.at, self.seq).cmp(&(other.at, other.seq))
    }
}

#[derive(Default)]
pub(crate) struct MidiSchedule {
    heap: BinaryHeap<Reverse<Waiting>>,
    next_seq: u64,
}

impl MidiSchedule {
    pub(crate) fn push(&mut self, at: Instant, bytes: Vec<u8>) {
        self.push_entry(at, false, bytes);
    }

    pub(crate) fn push_untimed(&mut self, at: Instant, bytes: Vec<u8>) {
        self.push_entry(at, true, bytes);
    }

    fn push_entry(&mut self, at: Instant, untimed: bool, bytes: Vec<u8>) {
        self.heap.push(Reverse(Waiting {
            at,
            seq: self.next_seq,
            untimed,
            bytes,
        }));
        self.next_seq = self.next_seq.wrapping_add(1);
    }

    /// When the last waiting message of `bytes`'s stream is due, if one waits.
    pub(crate) fn latest_of_stream(&self, bytes: &[u8]) -> Option<Instant> {
        let wanted = stream(bytes)?;
        self.heap
            .iter()
            .filter(|Reverse(waiting)| stream(&waiting.bytes) == Some(wanted))
            .map(|Reverse(waiting)| waiting.at)
            .max()
    }

    pub(crate) fn next_due(&self) -> Option<Instant> {
        self.heap.peek().map(|Reverse(waiting)| waiting.at)
    }

    pub(crate) fn pop_due(&mut self, now: Instant) -> Option<Vec<u8>> {
        if self.next_due()? > now {
            return None;
        }
        self.heap.pop().map(|Reverse(waiting)| waiting.bytes)
    }

    /// Takes the note-offs and the untimed messages that waited behind their stream, in the
    /// order they were due, for a sink about to change, and drops the rest: an untimed note-on
    /// goes only ahead of a later note-off of its note, so the old sink keeps no note sounding.
    pub(super) fn take_note_offs(&mut self) -> Vec<Vec<u8>> {
        let latest_first = std::mem::take(&mut self.heap).into_sorted_vec();
        let mut taken: Vec<Vec<u8>> = Vec::new();
        for Reverse(waiting) in latest_first {
            let bytes = &waiting.bytes;
            let note_on = bytes.first().is_some_and(|status| status & 0xF0 == 0x90);
            let kept = if is_note_off(bytes) {
                true
            } else if note_on {
                waiting.untimed
                    && taken
                        .iter()
                        .any(|off| is_note_off(off) && same_note(off, bytes))
            } else {
                waiting.untimed
            };
            if kept {
                taken.push(waiting.bytes);
            }
        }
        taken.reverse();
        taken
    }

    /// Takes the note-offs, in time order, then the All Notes Offs, as a MIDI Stop stamps ahead,
    /// then the untimed messages that waited behind their stream, and drops what else waits, but
    /// a note-on no waiting note-off of its note follows, a key kept down through Pause, stays for
    /// its time, and so do clocks, of pulses already played. An untimed note-on a waiting
    /// note-off of its note follows leaves among the note-offs, ahead of that one.
    pub(crate) fn flush(&mut self) -> Vec<Vec<u8>> {
        let latest_first = std::mem::take(&mut self.heap).into_sorted_vec();
        let mut note_offs: Vec<Vec<u8>> = Vec::new();
        let mut all_notes_offs = Vec::new();
        let mut untimed_messages = Vec::new();
        for Reverse(waiting) in latest_first {
            let bytes = &waiting.bytes;
            let note_on = bytes.first().is_some_and(|status| status & 0xF0 == 0x90);
            let turned_off = note_on && note_offs.iter().any(|off| same_note(off, bytes));
            if is_note_off(bytes) || waiting.untimed && turned_off {
                note_offs.push(waiting.bytes);
            } else if matches!(bytes[..], [status, 123, _] if status & 0xF0 == 0xB0) {
                all_notes_offs.push(waiting.bytes);
            } else if waiting.untimed {
                untimed_messages.push(waiting.bytes);
            } else if bytes[..] == [0xF8] || note_on && !turned_off {
                self.heap.push(Reverse(waiting));
            }
        }
        untimed_messages.extend(all_notes_offs);
        untimed_messages.extend(note_offs);
        untimed_messages.reverse();
        untimed_messages
    }

    pub(super) fn clear(&mut self) {
        self.heap.clear();
    }
}

/// The stream of a channel message whose order on the wire matters: a note's on and off, one
/// controller or key pressure, or a channel's program, pressure or bend. System messages have none.
fn stream(bytes: &[u8]) -> Option<(u8, u8)> {
    let status = *bytes.first()?;
    match status & 0xF0 {
        0x80 | 0x90 => Some((0x90 | status & 0x0F, *bytes.get(1)?)),
        0xA0 | 0xB0 => Some((status, *bytes.get(1)?)),
        0xC0..=0xE0 => Some((status, 0)),
        _ => None,
    }
}

fn same_note(a: &[u8], b: &[u8]) -> bool {
    a[0] & 0x0F == b[0] & 0x0F && a.get(1) == b.get(1)
}

fn is_note_off(bytes: &[u8]) -> bool {
    match bytes {
        [status, ..] if status & 0xF0 == 0x80 => true,
        [status, _, 0, ..] => status & 0xF0 == 0x90,
        _ => false,
    }
}

#[cfg(test)]
mod tests;
