//! One Arp pool: an instrument's keys down on one layer, in the order they joined, and where its
//! pattern is. A key joining or leaving, a release or a Retrig window closing alike, keeps the
//! pattern's place: it goes on from the note due next, or from a key that joined just before that
//! note.

use super::held_keys::KeyPress;
use super::link_arp_clock::ArpTime;
use super::link_arp_order::{NoteId, Pass, Pattern, PatternNote};
use super::{ArpMode, ArpSpeed, ArpTiming, NativeLinkArp};
use platform_core::{INSTRUMENT_COUNT, LAYER_COUNT};

/// A Retrig hit's place among its event's hits, for its key's place in the Arp pool: the time
/// between the hits, where the first falls and where they end, and once queued the hit's own
/// place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::native_runner) struct ArpGap {
    pub(super) gap: u64,
    pub(super) first: u64,
    pub(super) end: u64,
    pub(super) at: Option<u64>,
}

impl ArpGap {
    /// Where the presence ends of a key this hit brings `now`: an earlier hit's after the Gate of
    /// the gap, the last hit's at the key's Off.
    fn until(self, now: u64, gate_pct: u8) -> Option<u64> {
        let at = self.at.unwrap_or(now);
        (at + self.gap + self.gap / 2 < self.end).then(|| at + self.gap * u64::from(gate_pct) / 100)
    }
}

/// A key down in a pool: its press, for an earlier Retrig hit's key the place its presence
/// ends, and whether a turn struck it, so its release ends that hit even once its slot is no
/// longer struck.
#[derive(Clone, Debug)]
pub(super) struct PoolKey {
    pub(super) press: KeyPress,
    pub(super) until: Option<u64>,
    pub(super) struck: bool,
}

/// One instrument's keys down on one layer, in the order they joined, with where its pattern is:
/// the turn it plays next, the note it played last, the pass's Rotating step and Random draw, when
/// that turn falls and the Speed and Timing that placed it, the Custom step it played last, and a
/// buffer to build the pattern in.
#[derive(Clone, Debug, Default)]
pub(super) struct ArpPool {
    pub(super) keys: Vec<PoolKey>,
    pub(super) place: usize,
    pub(super) last: Option<NoteId>,
    /// Where the note it played last sorts, as `rank` has it, even once that note's key left.
    pub(super) played: Option<(i32, i8)>,
    /// Whether this pass has played its top on Bounce.
    pub(super) turned: bool,
    pub(super) rotation: usize,
    pub(super) seed: u32,
    pub(super) next: Option<ArpTime>,
    pub(super) clocked: Option<(ArpSpeed, ArpTiming)>,
    /// The Custom step it played last, for Assign to mark; a turn of another Mode clears it.
    pub(super) step: Option<usize>,
    scratch: Vec<PatternNote>,
    /// The (pitch, pad voice) of each release let go here and of each key a restamp dropped, for the
    /// fuzz to tell a key's own Off from a key lost.
    #[cfg(test)]
    pub(super) let_go_log: Vec<(u8, Option<u8>)>,
    #[cfg(test)]
    pub(super) dropped_log: Vec<(u8, Option<u8>)>,
}

/// A pool's pass as it was before keys join or leave: its notes in the order they play, those
/// from its place on still to play, on Up, Down, Bounce and Octave Spread where the note it
/// played last sorts, as `rank` has it, and whether it has turned at its top on Bounce.
pub(super) struct PassNotes {
    pub(super) notes: Vec<NoteId>,
    pub(super) played: Option<(i32, i8)>,
    pub(super) turned: bool,
}

impl ArpPool {
    /// The pool's pattern for its current pass under `arp`; hand it back with `put_back`.
    pub(super) fn pattern(
        &mut self,
        arp: &NativeLinkArp,
        struck: impl Fn(&KeyPress) -> bool,
    ) -> Pattern {
        let pass = Pass {
            mode: arp.mode,
            octaves: arp.octave_spread,
            rotation: self.rotation,
            seed: self.seed,
        };
        Pattern::of(&self.keys, struck, pass, std::mem::take(&mut self.scratch))
    }

    pub(super) fn put_back(&mut self, pattern: Pattern) {
        self.scratch = pattern.into_buffer();
    }

    /// The notes of the pool's pass; None for an empty pool, and for a Custom one, whose place is
    /// its step whatever keys join or leave.
    pub(super) fn pass_notes(
        &mut self,
        arp: &NativeLinkArp,
        struck: impl Fn(&KeyPress) -> bool,
    ) -> Option<PassNotes> {
        if self.keys.is_empty() || arp.mode == ArpMode::Custom {
            return None;
        }
        let pattern = self.pattern(arp, struck);
        let notes = (0..pattern.turns())
            .filter_map(|place| pattern.id_at(&self.keys, place))
            .collect();
        let sorted = matches!(
            arp.mode,
            ArpMode::Up | ArpMode::Down | ArpMode::Bounce | ArpMode::OctaveSpread
        );
        self.put_back(pattern);
        Some(PassNotes {
            notes,
            played: self.played.filter(|_| sorted),
            turned: self.turned && arp.mode == ArpMode::Bounce,
        })
    }

    /// Goes on after keys joined or left from the first note of `pass` still to play and still
    /// in the pattern, so keys leaving before it skip nothing, on Bounce on the leg that note was
    /// on and never the note it played last, so it turns at a new top without playing it twice.
    /// Keys that joined just before that note play first when their place is still ahead in this
    /// pass: on Up, Down, Bounce and Octave Spread when they sort past the note it played last,
    /// on its leg's way, even if that note left, and on Bounce once it has turned at its top only
    /// on the way down; on the other modes always. A pass that was over, or whose notes still to
    /// play all left, takes the keys that joined at its end the same way; with none ahead it is
    /// over, so the next turn starts a new one, keys that joined in their places there.
    pub(super) fn follow(
        &mut self,
        pass: PassNotes,
        arp: &NativeLinkArp,
        struck: impl Fn(&KeyPress) -> bool,
    ) {
        if self.keys.is_empty() {
            return;
        }
        // Only Bounce plays a note twice a pass: once before its turn-around and once after.
        let turns = pass.notes.len();
        let pattern = self.pattern(arp, struck);
        let next = pass
            .notes
            .get(self.place..)
            .unwrap_or_default()
            .iter()
            .enumerate()
            .find_map(|(index, id)| {
                let bounce = arp.mode == ArpMode::Bounce;
                if bounce && self.last == Some(*id) {
                    return None;
                }
                let down = bounce && 2 * (self.place + index) > turns;
                pattern.place_of(&self.keys, *id, down)
            });
        let ahead = |place: usize| {
            let Some(played) = pass.played else {
                return true;
            };
            let rank = pattern.rank_at(&self.keys, place);
            // Ties sort the key that joined last after: the way up past the note played, the way
            // down before it.
            let down = arp.mode == ArpMode::Down
                || (arp.mode == ArpMode::Bounce && 2 * place > pattern.turns());
            if pass.turned && !down {
                return false;
            }
            rank.is_some_and(|rank| if down { rank < played } else { rank >= played })
        };
        // The note it played last, pressed again, is not ahead of itself.
        let joined = |place: &usize| {
            pattern
                .id_at(&self.keys, *place)
                .is_some_and(|id| !pass.notes.contains(&id) && Some(id) != self.last)
                && ahead(*place)
        };
        let next = next.unwrap_or(pattern.turns());
        self.place = (0..next).rev().take_while(joined).last().unwrap_or(next);
        self.put_back(pattern);
    }

    /// Lets go of the pool's key `pitch` on `pad_voice`, or with none on every voice.
    /// Takes out the keys of `pitch` on `pad_voice`; true when a turn struck one of them.
    pub(super) fn let_go(&mut self, pitch: u8, pad_voice: Option<u8>) -> bool {
        #[cfg(test)]
        self.let_go_log.push((pitch, pad_voice));
        let mut struck = false;
        self.keys.retain(|key| {
            let stays = key.press.pitch != pitch
                || pad_voice
                    .is_some_and(|pad_voice| key.press.sound.pad_voice() != Some(pad_voice));
            struck |= !stays && key.struck;
            stays
        });
        struck
    }

    /// Whether a key is down up to `now`: one whose Retrig window ends at `now` still is.
    pub(super) fn holds_keys_at(&self, now: Option<ArpTime>) -> bool {
        self.keys.iter().any(|key| match (key.until, now) {
            (Some(until), Some(ArpTime::At(now))) => until >= now,
            _ => true,
        })
    }

    /// Takes out the Retrig hits' keys whose presence ended by `at`, as releases do.
    pub(super) fn close_windows(
        &mut self,
        at: ArpTime,
        arp: &NativeLinkArp,
        struck: impl Fn(&KeyPress) -> bool + Copy,
    ) {
        let ArpTime::At(at) = at else {
            return;
        };
        let closes = |key: &PoolKey| key.until.is_some_and(|until| until <= at);
        if !self.keys.iter().any(closes) {
            return;
        }
        let pass = self.pass_notes(arp, struck);
        self.keys.retain(|key| !closes(key));
        if let Some(pass) = pass {
            self.follow(pass, arp, struck);
        }
    }

    /// Puts `press`'s key down at `now`, or presses a key already down again in its place; its
    /// Retrig hit, if it is an earlier one, keeps it only for the Gate of its gap.
    pub(super) fn join(&mut self, press: KeyPress, arp: &NativeLinkArp, now: Option<ArpTime>) {
        let until = match (now, press.arp_gap) {
            (Some(ArpTime::At(now)), Some(hit)) => hit.until(now, arp.gate_pct),
            _ => None,
        };
        let same = |key: &PoolKey| {
            (key.press.pitch, key.press.sound.pad_voice()) == (press.pitch, press.sound.pad_voice())
        };
        match self.keys.iter_mut().find(|key| same(key)) {
            Some(key) => {
                key.press = press;
                key.until = until;
            }
            None => self.keys.push(PoolKey {
                press,
                until,
                struck: false,
            }),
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
