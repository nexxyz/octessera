//! One Arp pool: an instrument's keys down on one layer, in the order they joined, and where its
//! pattern is. A key joining or leaving, a release or a Retrig window closing alike, keeps the
//! pattern's place: it goes on from the note due next, or from a key that joined just before that
//! note. Each key is the turn of what holds it, a tile or a lane: where a finger and the layer's
//! steps hold one tile, the last to press plays, over the other, and each lets go of only its own.

use super::link_arp_clock::ArpTime;
use super::link_arp_order::{rank, NoteId, Pass, Pattern, Rank};
use super::link_events::LinkPress;
use super::pad::Pad;
use super::player::ArpTurn;
use super::scan_lanes::ScanLine;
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
/// ends.
#[derive(Clone, Debug)]
pub(super) struct PoolKey {
    pub(super) press: LinkPress,
    pub(super) holder: TurnHolder,
    pub(super) until: Option<u64>,
}

/// What a turn belongs to: a lane while its layer scans, as the line reads one tile a lane, else a
/// tile, held live or lit.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) enum TurnHolder {
    Tile(Pad),
    Lane(u8),
}

/// A key as the pattern has it, one turn: its note and what holds it.
pub(super) type KeyId = (u8, TurnHolder);

impl PoolKey {
    pub(super) fn id(&self) -> KeyId {
        (self.press.key.note, self.holder)
    }

    pub(super) fn is_turn_of(&self, note: u8, turn: &ArpTurn) -> bool {
        (self.id(), self.press.live_tile) == ((note, turn.holder), turn.live_tile)
    }

    fn same_holder(&self, other: &Self) -> bool {
        (self.id(), self.press.live_tile) == (other.id(), other.press.live_tile)
    }
}

/// One instrument's keys down on one layer, in the order they joined, with where its pattern is:
/// the turn it plays next, the note it played last, the pass's Rotating step and Random draw, when
/// that turn falls and the Speed and Timing that placed it, the Custom step it played last, and the
/// pattern as last built.
#[derive(Clone, Debug, Default)]
pub(super) struct ArpPool {
    pub(super) keys: Vec<PoolKey>,
    /// Keys down under one of `keys` with the same id that another holder pressed
    /// later, in the order they went under; the last one plays again once that key leaves.
    pub(super) covered: Vec<PoolKey>,
    pub(super) place: usize,
    pub(super) last: Option<NoteId>,
    /// Where the note it played last sorts, as `rank` has it, even once that note's key left.
    pub(super) played: Option<Rank>,
    /// Whether this pass has played its top on Bounce.
    pub(super) turned: bool,
    pub(super) rotation: usize,
    pub(super) seed: u32,
    pub(super) next: Option<ArpTime>,
    pub(super) clocked: Option<(ArpSpeed, ArpTiming)>,
    /// The Custom step it played last, for Assign to mark; a turn of another Mode clears it.
    pub(super) step: Option<usize>,
    built: Option<Pattern>,
    /// Whether keys joined, left or moved since the pattern was built.
    changed: bool,
    /// The ids of the keys down as `pass_notes` last read them, and as they are now, sorted.
    stood: Vec<KeyId>,
    down: Vec<KeyId>,
    /// The note and pad of each key a Reset Instrument dropped, for the fuzz to tell it from a key
    /// lost.
    #[cfg(test)]
    pub(super) dropped_log: Vec<(u8, Pad)>,
}

/// A pool's pass as it was before keys join or leave: its notes in the order they play, those
/// from its place on still to play, on Up, Down, Bounce and Octave Spread where the note it
/// played last sorts, as `rank` has it, and whether it has turned at its top on Bounce.
pub(super) struct PassNotes {
    pub(super) notes: Vec<NoteId>,
    pub(super) played: Option<Rank>,
    pub(super) turned: bool,
}

impl ArpPool {
    /// The pool's pattern for its current pass under `arp`, built again only if the keys or the pass
    /// changed; hand it back with `put_back`.
    pub(super) fn pattern(&mut self, arp: &NativeLinkArp) -> Pattern {
        let pass = Pass {
            mode: arp.mode,
            octaves: arp.octave_spread,
            rotation: self.rotation,
            seed: self.seed,
        };
        let changed = std::mem::take(&mut self.changed);
        match self.built.take() {
            Some(built) if !changed && built.pass() == pass => built,
            built => {
                let buffer = built.map(Pattern::into_buffer).unwrap_or_default();
                Pattern::of(&self.keys, pass, buffer)
            }
        }
    }

    /// Every key plays `transpose` off its note from now on, as its turns do, so the copies that fit
    /// under note 127 are those of now; the pattern goes on from its place.
    pub(super) fn transpose_to(&mut self, transpose: i8, arp: &NativeLinkArp) {
        let stands = |key: &PoolKey| key.press.key.transpose == transpose;
        if self.keys.iter().chain(&self.covered).all(stands) {
            return;
        }
        let pass = self.pass_notes(arp);
        for key in self.all_keys_mut() {
            key.press.key.transpose = transpose;
        }
        self.changed = true;
        if let Some(pass) = pass {
            self.follow(pass, arp);
        }
    }

    pub(super) fn put_back(&mut self, pattern: Pattern) {
        self.built = Some(pattern);
    }

    /// The notes of the pool's pass; None for an empty pool, and for a Custom one, whose place is
    /// its step whatever keys join or leave.
    pub(super) fn pass_notes(&mut self, arp: &NativeLinkArp) -> Option<PassNotes> {
        if self.keys.is_empty() || arp.mode == ArpMode::Custom {
            return None;
        }
        self.stood.clear();
        self.stood.extend(self.keys.iter().map(PoolKey::id));
        let pattern = self.pattern(arp);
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

    /// Lets each key that joined since `pass` was read take over from one of its note that left, in
    /// the pass and as the note played last, so a note that goes from one tile to another at one
    /// instant keeps its place.
    pub(super) fn hand_on(&mut self, pass: &mut PassNotes, arp: &NativeLinkArp) {
        self.stood.sort_unstable();
        self.down.clear();
        self.down.extend(self.keys.iter().map(PoolKey::id));
        self.down.sort_unstable();
        let mut taken = None;
        for left in &self.stood {
            if self.down.binary_search(left).is_ok() {
                continue;
            }
            let joined = |id: &&KeyId| {
                id.0 == left.0 && Some(**id) > taken && self.stood.binary_search(id).is_err()
            };
            let Some(heir) = self.down.iter().copied().find(|id| joined(&id)) else {
                continue;
            };
            taken = Some(heir);
            for note in pass.notes.iter_mut().filter(|note| note.0 == *left) {
                note.0 = heir;
            }
            if let Some((_, shift)) = self.last.filter(|last| last.0 == *left) {
                self.last = Some((heir, shift));
                let rank = rank(arp.mode, heir, shift);
                self.played = self.played.map(|_| rank);
                pass.played = pass.played.map(|_| rank);
            }
        }
    }

    /// Whether keys joined, left or moved since the pattern was last read.
    pub(super) fn changed(&self) -> bool {
        self.changed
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
    pub(super) fn follow(&mut self, pass: PassNotes, arp: &NativeLinkArp) {
        if self.keys.is_empty() {
            return;
        }
        // Only Bounce plays a note twice a pass: once before its turn-around and once after.
        let turns = pass.notes.len();
        let pattern = self.pattern(arp);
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

    /// Takes out the keys `stays` does not pick, a covered key playing in the place of the one
    /// over it.
    pub(super) fn retain(&mut self, mut stays: impl FnMut(&PoolKey) -> bool) {
        self.covered.retain(&mut stays);
        if self.covered.is_empty() {
            let down = self.keys.len();
            self.keys.retain(stays);
            self.changed |= self.keys.len() != down;
            return;
        }
        let mut index = 0;
        while index < self.keys.len() {
            let key = &mut self.keys[index];
            if stays(key) {
                index += 1;
                continue;
            }
            let id = key.id();
            match self.covered.iter().rposition(|under| under.id() == id) {
                Some(under) => {
                    *key = self.covered.remove(under);
                    index += 1;
                }
                None => {
                    self.keys.remove(index);
                    self.changed = true;
                }
            }
        }
    }

    /// Every key down, those that play first.
    pub(super) fn all_keys_mut(&mut self) -> impl Iterator<Item = &mut PoolKey> {
        self.keys.iter_mut().chain(&mut self.covered)
    }

    /// Whether the window of a Retrig hit's key closes by `at`.
    pub(super) fn closes_by(&self, at: u64) -> bool {
        let mut keys = self.keys.iter().chain(&self.covered);
        keys.any(|key| key.until.is_some_and(|until| until <= at))
    }

    /// After keys moved to other pitches: one that meets another holder's goes under it, a second
    /// one of the same holder goes, and a covered one with nothing over it any more plays.
    pub(super) fn settle_moved_keys(&mut self) {
        self.changed = true;
        let mut index = 1;
        while index < self.keys.len() {
            let id = self.keys[index].id();
            if self.keys[..index].iter().any(|over| over.id() == id) {
                let key = self.keys.remove(index);
                self.covered.push(key);
            } else {
                index += 1;
            }
        }
        index = 0;
        while index < self.covered.len() {
            let key = &self.covered[index];
            let mut down = self.keys.iter().chain(&self.covered[..index]);
            if down.any(|other| other.same_holder(key)) {
                self.covered.remove(index);
            } else if self.keys.iter().all(|over| over.id() != key.id()) {
                let key = self.covered.remove(index);
                self.keys.push(key);
            } else {
                index += 1;
            }
        }
    }

    /// Whether a key is down up to `now`: one whose Retrig window ends at `now` still is.
    pub(super) fn holds_keys_at(&self, now: Option<ArpTime>) -> bool {
        let mut keys = self.keys.iter().chain(&self.covered);
        keys.any(|key| match (key.until, now) {
            (Some(until), Some(ArpTime::At(now))) => until >= now,
            _ => true,
        })
    }

    /// Takes out the Retrig hits' keys whose presence ended by `at`, as releases do.
    pub(super) fn close_windows(&mut self, at: ArpTime, arp: &NativeLinkArp) {
        let ArpTime::At(at) = at else {
            return;
        };
        if !self.closes_by(at) {
            return;
        }
        self.retain_in_place(arp, |key| key.until.is_none_or(|until| until > at));
    }

    /// Keeps only the keys `stays` names, the pattern going on from its place.
    pub(super) fn retain_in_place(
        &mut self,
        arp: &NativeLinkArp,
        stays: impl Fn(&PoolKey) -> bool,
    ) {
        let pass = self.pass_notes(arp);
        self.retain(stays);
        if let Some(pass) = pass {
            self.follow(pass, arp);
        }
    }

    /// Puts `press`'s key down at `now`, or presses a key already down again in its place, over
    /// another holder's, which stays down under it; its Retrig hit, if it is an earlier one, keeps
    /// it only for the Gate of its gap. On a scan the next tile of a lane presses the lane's key of
    /// its note again, on its own pad.
    pub(super) fn join(
        &mut self,
        press: LinkPress,
        arp: &NativeLinkArp,
        line: &ScanLine,
        now: Option<ArpTime>,
    ) {
        let until = match (now, press.arp_gap) {
            (Some(ArpTime::At(now)), Some(hit)) => hit.until(now, arp.gate_pct),
            _ => None,
        };
        let holder = line.holder(press.key.pad, press.live_tile);
        let joining = PoolKey {
            press,
            holder,
            until,
        };
        let down = self.keys.iter().position(|key| key.id() == joining.id());
        let Some(down) = down else {
            self.keys.push(joining);
            self.changed = true;
            return;
        };
        let over = std::mem::replace(&mut self.keys[down], joining);
        let key = &self.keys[down];
        // Where its copies end moves with the transpose.
        self.changed |= over.press.key.transpose != key.press.key.transpose;
        self.covered.retain(|under| !under.same_holder(key));
        if !over.same_holder(key) {
            self.covered.push(over);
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
