//! Where a routed press or release came from: its tile, or on a scan its lane, so a tile's Off
//! can drop that tile's presses still waiting.

use super::super::super::scan_lanes::scan_lane;
use super::super::super::{NativeLinkLayer, ScanMode};
use super::tile_hits::tile_index;
use crate::native_runner::held_keys::KeyEvent;
use platform_core::TileTriggerIntent;

/// Names the tile of the press or release last routed into `keys`, or on a scan its lane, since a
/// scan's Off comes from the lane's next tile.
pub(super) fn tag_last(
    keys: &mut [KeyEvent],
    sense: Option<&NativeLinkLayer>,
    intent: &TileTriggerIntent,
) {
    let tile = Some(match sense {
        Some(sense) if sense.scan_mode == ScanMode::Scanning => scan_lane(sense, intent) as u8,
        _ => tile_index(intent.x, intent.y),
    });
    match keys.last_mut() {
        Some(KeyEvent::Press(press)) => press.origin = tile,
        Some(KeyEvent::Release { tile: from, .. }) => *from = tile,
        _ => {}
    }
}
