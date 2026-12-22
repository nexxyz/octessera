//! Where a note-on's voice goes: a free lane, or the lane of a voice a steal takes.

/// The voice a note-on steals: its own instrument's while that is at its limit, any instrument's
/// while the pool is full and its own gave none, and None while a free lane takes the note.
pub(super) fn steal_victim(
    at_slot_limit: bool,
    free_lane: Option<usize>,
    slot_victim: impl FnOnce() -> Option<usize>,
    device_victim: impl FnOnce() -> Option<usize>,
) -> Option<usize> {
    at_slot_limit
        .then(slot_victim)
        .flatten()
        .or_else(|| free_lane.is_none().then(device_victim).flatten())
}

/// With a free lane, a steal fades its victim out in place and the new note takes the free lane;
/// only a full pool hands the victim's lane straight to the new note.
pub(super) fn split_steal(
    victim_lane: Option<usize>,
    free_lane: Option<usize>,
) -> (Option<usize>, Option<usize>) {
    match (victim_lane, free_lane) {
        (Some(victim), Some(_)) => (None, Some(victim)),
        _ => (victim_lane, None),
    }
}
