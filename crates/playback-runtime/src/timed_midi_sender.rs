use std::cmp::{Ordering, Reverse};
use std::collections::BinaryHeap;
use std::sync::mpsc::{self, SyncSender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

pub type MidiSink = Box<dyn FnMut(&[u8]) -> Result<(), String> + Send>;

const SENDER_STOPPED: &str = "MIDI sender stopped";

enum Command {
    Send { at: Option<Instant>, bytes: Vec<u8> },
    Flush,
    Panic { done: SyncSender<()> },
    SetSink(Option<MidiSink>),
}

/// How the sender thread sleeps. On the boards it outranks the runtime thread on the same
/// core, so a wake preempts the runtime; a message it would reach in time anyway does not
/// wake it.
#[derive(Clone, Copy)]
enum Sleep {
    Awake,
    UntilMessage,
    Until(Instant),
}

struct Inbox {
    commands: Vec<Command>,
    sleep: Sleep,
    stopped: bool,
}

struct Shared {
    inbox: Mutex<Inbox>,
    wake: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Inbox> {
        self.inbox.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Queues a command due at `due` (now when `None`).
    fn post(&self, command: Command, due: Option<Instant>) -> Result<(), String> {
        let mut inbox = self.lock();
        if inbox.stopped {
            return Err(SENDER_STOPPED.into());
        }
        inbox.commands.push(command);
        let wake = match inbox.sleep {
            Sleep::Awake => false,
            Sleep::UntilMessage => true,
            Sleep::Until(deadline) => due.is_none_or(|due| due < deadline),
        };
        if wake {
            inbox.sleep = Sleep::Awake;
            drop(inbox);
            self.wake.notify_one();
        }
        Ok(())
    }

    fn stop(&self) {
        let mut inbox = self.lock();
        inbox.stopped = true;
        inbox.commands.clear();
        drop(inbox);
        self.wake.notify_one();
    }
}

struct Worker {
    shared: Arc<Shared>,
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.shared.stop();
    }
}

/// Marks the sender stopped when its thread ends, also by a panic in an output.
struct StopOnExit(Arc<Shared>);

impl Drop for StopOnExit {
    fn drop(&mut self) {
        self.0.stop();
    }
}

/// Sends MIDI from one thread per output, holding timestamped messages until they are due.
/// A failing output (a device unplugged, or a host that stopped reading) is logged, not
/// reported: plugging and unplugging MIDI is normal use.
pub struct TimedMidiSender {
    thread_name: &'static str,
    on_start: fn(),
    worker: Option<Worker>,
}

impl TimedMidiSender {
    pub fn new(thread_name: &'static str, on_start: fn()) -> Self {
        Self {
            thread_name,
            on_start,
            worker: None,
        }
    }

    pub fn set_sink(&mut self, sink: Option<MidiSink>) -> Result<(), String> {
        if sink.is_none() && self.worker.is_none() {
            return Ok(());
        }
        self.command(Command::SetSink(sink))
    }

    pub fn send(&mut self, at: Option<Instant>, bytes: &[u8]) -> Result<(), String> {
        let Some(worker) = &self.worker else {
            return Ok(());
        };
        let bytes = bytes.to_vec();
        worker.shared.post(Command::Send { at, bytes }, at)
    }

    pub fn flush(&mut self) -> Result<(), String> {
        if self.worker.is_none() {
            return Ok(());
        }
        self.command(Command::Flush)
    }

    pub fn panic(&mut self) -> Result<(), String> {
        if self.worker.is_none() {
            return Ok(());
        }
        let (done, result) = mpsc::sync_channel(1);
        self.command(Command::Panic { done })?;
        result.recv().map_err(|_| SENDER_STOPPED.into())
    }

    fn command(&mut self, command: Command) -> Result<(), String> {
        if self.worker.is_none() {
            self.worker = Some(self.spawn()?);
        }
        let Some(worker) = &self.worker else {
            return Err(SENDER_STOPPED.into());
        };
        worker.shared.post(command, None)
    }

    fn spawn(&self) -> Result<Worker, String> {
        let shared = Arc::new(Shared {
            inbox: Mutex::new(Inbox {
                commands: Vec::new(),
                sleep: Sleep::Awake,
                stopped: false,
            }),
            wake: Condvar::new(),
        });
        let thread_shared = Arc::clone(&shared);
        let on_start = self.on_start;
        std::thread::Builder::new()
            .name(self.thread_name.into())
            .spawn(move || {
                let _stop = StopOnExit(Arc::clone(&thread_shared));
                on_start();
                run(&thread_shared);
            })
            .map_err(|error| format!("MIDI sender thread failed to start: {error}"))?;
        Ok(Worker { shared })
    }
}

pub(crate) fn midi_panic_messages() -> impl Iterator<Item = Vec<u8>> {
    (0..16_u8).flat_map(|channel| {
        [
            vec![0xB0 | channel, 120, 0],
            vec![0xB0 | channel, 121, 0],
            vec![0xB0 | channel, 123, 0],
        ]
    })
}

#[derive(Default)]
struct Output {
    sink: Option<MidiSink>,
    failing: bool,
}

impl Output {
    fn emit(&mut self, bytes: &[u8]) {
        let Some(sink) = self.sink.as_mut() else {
            return;
        };
        match sink(bytes) {
            Ok(()) => self.failing = false,
            Err(error) if !self.failing => {
                self.failing = true;
                eprintln!("MIDI output is not taking messages: {error}");
            }
            Err(_) => {}
        }
    }

    fn replace(&mut self, sink: Option<MidiSink>) {
        self.sink = sink;
        self.failing = false;
    }
}

fn run(shared: &Shared) {
    let mut schedule = MidiSchedule::default();
    let mut output = Output::default();
    loop {
        if let Some(bytes) = schedule.pop_due(Instant::now()) {
            output.emit(&bytes);
            continue;
        }
        let mut inbox = shared.lock();
        if inbox.stopped {
            return;
        }
        if inbox.commands.is_empty() {
            let due = schedule.next_due();
            inbox.sleep = due.map_or(Sleep::UntilMessage, Sleep::Until);
            let mut inbox = match due {
                None => shared
                    .wake
                    .wait(inbox)
                    .unwrap_or_else(PoisonError::into_inner),
                Some(due) => {
                    shared
                        .wake
                        .wait_timeout(inbox, due.saturating_duration_since(Instant::now()))
                        .unwrap_or_else(PoisonError::into_inner)
                        .0
                }
            };
            inbox.sleep = Sleep::Awake;
            continue;
        }
        let commands = std::mem::take(&mut inbox.commands);
        drop(inbox);
        for command in commands {
            handle(command, &mut schedule, &mut output);
        }
    }
}

fn handle(command: Command, schedule: &mut MidiSchedule, output: &mut Output) {
    match command {
        Command::Send { at: None, bytes } => {
            // Stamped messages already due go out first, so this one cannot pass them, and it
            // waits behind any of its stream that are not due yet.
            while let Some(due) = schedule.pop_due(Instant::now()) {
                output.emit(&due);
            }
            match schedule.latest_of_stream(&bytes) {
                Some(at) => schedule.push_untimed(at, bytes),
                None => output.emit(&bytes),
            }
        }
        Command::Send {
            at: Some(at),
            bytes,
        } => schedule.push(at, bytes),
        Command::Flush => {
            for bytes in schedule.flush() {
                output.emit(&bytes);
            }
        }
        Command::Panic { done } => {
            schedule.clear();
            for message in midi_panic_messages() {
                output.emit(&message);
            }
            let _ = done.send(());
        }
        Command::SetSink(next) => {
            for bytes in schedule.take_note_offs() {
                output.emit(&bytes);
            }
            output.replace(next);
        }
    }
}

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
    fn take_note_offs(&mut self) -> Vec<Vec<u8>> {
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

    fn clear(&mut self) {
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
