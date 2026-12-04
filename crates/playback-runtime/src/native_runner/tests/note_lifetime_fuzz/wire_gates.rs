//! What the stall run's wire must show at the end: every One-Shot MIDI note within its Gate,
//! neither longer nor shorter, and nothing left sounding.

use super::wire::{Sent, Wire};
use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

/// How far a note-off may leave before its Gate ends, for the rounding of its stamp.
const EARLY: Duration = Duration::from_millis(1);

impl Wire {
    /// Once the sender has sent what it still holds: every One-Shot MIDI note leaves the wire
    /// within its Gate: its note-off, a later note-off of its key or All Notes Off on its channel
    /// goes out no later than its Gate after its note-on did, or, when the runtime did not run
    /// then, as a stall or a catch-up read keeps it from running, as soon as it ran again. A
    /// note-on of a key still sounding, as a live note-on, which leaves at once, can overtake a
    /// sequenced one, which waits for its stamp, strikes it again: the key may then sound until
    /// the later of the two Gates ends. A Hold note-on after it keeps the key sounding until its
    /// own note-off, which nothing but the runner, a flush or a Panic sends: no One-Shot's
    /// scheduled end silences it; a One-Shot note-on after a Hold one ends that held sound and
    /// runs its own Gate. Nor does any One-Shot end before the Gate of the key's first strike,
    /// from its stamp, but by an end the runner asked for in that call, a flush or a Panic. And
    /// at the end no note-on is left without a note-off or All Notes Off after it.
    pub(super) fn assert_gates_held(&mut self, seed: u64) {
        self.drain();
        let mut sent = self.sent.clone();
        sent.sort_by_key(|sent| sent.at);
        let mut sounding = BTreeMap::new();
        // Every key sounding on the wire, and whether a Hold note-on holds it.
        let mut on_wire = BTreeMap::new();
        let (mut long, mut short, mut silenced) = (Vec::new(), Vec::new(), Vec::new());
        let mut ended_one_shots = 0;
        for Sent {
            at,
            bytes: [status, data, value],
            gate,
            cut,
        } in sent
        {
            let channel = status & 15;
            let ended = match status & 0xF0 {
                0x90 if value > 0 => {
                    let key = (channel, data);
                    on_wire.insert(key, gate.is_none());
                    match gate {
                        Some((gate, stamp)) => {
                            let gate = Duration::from_millis(u64::from(gate));
                            let (due, earliest) = (at + gate, stamp + gate);
                            let (on, until, first) =
                                sounding.get(&key).copied().unwrap_or((at, due, earliest));
                            sounding.insert(key, (on, until.max(due), first.min(earliest)));
                        }
                        None => {
                            sounding.remove(&key);
                        }
                    }
                    continue;
                }
                0x80 | 0x90 => vec![(channel, data)],
                0xB0 if [120, 123].contains(&data) => on_wire
                    .keys()
                    .filter(|(sounded, _)| *sounded == channel)
                    .copied()
                    .collect(),
                _ => continue,
            };
            for key in ended {
                if on_wire.remove(&key) == Some(true) && !cut {
                    silenced.push(format!("m{}.{} at {:?}", key.0, key.1, at - self.wakes[0]));
                }
                let Some((on, due, earliest)) = sounding.remove(&key) else {
                    continue;
                };
                ended_one_shots += 1;
                let woke = self.wakes[self.wakes.partition_point(|wake| *wake < due)..]
                    .first()
                    .copied();
                let name = format!("m{}.{}", key.0, key.1);
                if at > due && Some(at) > woke {
                    let (length, gate) = (at - on, due - on);
                    long.push(format!("{name} {length:?} for a {gate:?} Gate"));
                }
                if !cut && at + EARLY < earliest {
                    short.push(format!("{name} ended {:?} early", earliest - at));
                }
            }
        }
        assert!(
            ended_one_shots > 0,
            "seed {seed}: no One-Shot MIDI note on the wire"
        );
        assert!(
            long.is_empty(),
            "seed {seed}: One-Shot MIDI notes longer on the wire than their Gate: {long:?}"
        );
        assert!(
            short.is_empty(),
            "seed {seed}: One-Shot MIDI notes shorter on the wire than their Gate: {short:?}"
        );
        assert!(
            silenced.is_empty(),
            "seed {seed}: Hold notes a scheduled end silenced on the wire: {silenced:?}"
        );
        let left = on_wire.keys().collect::<BTreeSet<_>>();
        assert!(
            left.is_empty(),
            "seed {seed}: notes left sounding on the wire, as (channel, note): {left:?}"
        );
    }
}
