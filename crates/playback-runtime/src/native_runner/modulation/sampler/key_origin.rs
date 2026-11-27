//! For tests that trace a held key back to its tile: where a routed press came from.

use super::super::super::scan_lanes::scan_lane;
use super::super::super::{NativeLinkLayer, ScanMode};
use super::tile_hits::tile_index;
use crate::native_runner::held_keys::KeyEvent;
use platform_core::TileTriggerIntent;

/// Names the tile of the press last routed into `keys`, or on a scan its lane, since a scan's
/// Off comes from the lane's next tile.
pub(super) fn tag_last(
    keys: &mut [KeyEvent],
    sense: Option<&NativeLinkLayer>,
    intent: &TileTriggerIntent,
) {
    if let Some(KeyEvent::Press(press)) = keys.last_mut() {
        press.origin = Some(match sense {
            Some(sense) if sense.scan_mode == ScanMode::Scanning => scan_lane(sense, intent) as u8,
            _ => tile_index(intent.x, intent.y),
        });
    }
}
