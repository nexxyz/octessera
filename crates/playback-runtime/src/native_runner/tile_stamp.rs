use super::held_keys::{KeyEvent, Sound};
use super::pad_assignment::NativePadAssignment;
use super::tick_keys::drop_presses;
use super::{NativeRunner, NativeTileStamp, GRID_HEIGHT, GRID_WIDTH};
use crate::native_runner::InstrumentType;
use std::sync::Arc;

impl NativeRunner {
    pub(super) fn fast_tile_stamp_key(&mut self, slot: usize, key: &str, field: &str) -> bool {
        let number = self.menu.number_for_key(key);
        let level = self.menu.value_for_key(key);
        let Some(stamp) = self
            .instruments
            .get_mut(slot)
            .map(|instrument| &mut instrument.tile_stamp)
        else {
            return false;
        };
        let before = stamp.clone();
        match field {
            "tile.tuneSemis" => {
                if let Some(value) = number {
                    stamp.tune_semis = value.clamp(-24, 24) as i8;
                }
            }
            "tile.tuneCents" => {
                if let Some(value) = number {
                    stamp.tune_cents = value.clamp(-100, 100) as i8;
                }
            }
            "tile.level" => {
                stamp.level = match level.as_deref() {
                    Some("High") => Some("high".into()),
                    Some("Medium") => Some("medium".into()),
                    Some("Low") => Some("low".into()),
                    _ => None,
                };
            }
            _ => return false,
        }
        if *stamp != before {
            self.mark_fast_autosave_dirty();
        }
        true
    }

    pub(super) fn fast_sample_follow_key(&mut self, slot: usize, key: &str, field: &str) -> bool {
        let Some(follow) = self.menu.value_for_key(key).map(|value| value == "true") else {
            return false;
        };
        let Some(instrument) = self.instruments.get_mut(slot) else {
            return false;
        };
        let target = if field == "sample.followPitch" {
            &mut instrument.sample_follow_pitch
        } else {
            &mut instrument.sample_follow_transpose
        };
        if *target != follow {
            *target = follow;
            self.rebase_and_recompose_modulation_key(key);
            self.mark_fast_autosave_dirty();
        }
        true
    }

    pub(super) fn tile_stamp(&self, slot: usize) -> NativeTileStamp {
        self.instruments
            .get(slot)
            .map(|instrument| instrument.tile_stamp.clone())
            .unwrap_or_default()
    }

    /// The sample pad each tile of a Drum or Sampler `slot` is stamped with, by tile index.
    pub(super) fn tile_pads(&self, slot: usize) -> [Option<u8>; GRID_WIDTH * GRID_HEIGHT] {
        let mut pads = [None; GRID_WIDTH * GRID_HEIGHT];
        let Some(instrument) = self.instruments.get(slot) else {
            return pads;
        };
        for assignment in instrument.pad_assignments() {
            pads[assignment.y * GRID_WIDTH + assignment.x] = Some(assignment.pad as u8);
        }
        pads
    }

    /// A tile restamped to another pad, or cleared, no longer releases its old pad, so the keys
    /// `slot` holds on that old pad end now, and every press of the old pad still waiting for a
    /// Delay and every Arp turn on it go, whatever tile queued them: they could otherwise
    /// sound on a pad no release names any more.
    fn release_restamped_pads(&mut self, slot: usize, before: &[Option<u8>]) {
        let after = self.tile_pads(slot);
        let old_pads = before
            .iter()
            .zip(&after)
            .filter(|(before, after)| before.is_some() && before != after)
            .filter_map(|(before, _)| *before)
            .fold(0_u16, |pads, pad| pads | 1 << pad);
        let on_old_pad = |sound: &Sound| {
            matches!(sound, Sound::Drum(hit) | Sound::Sample(hit)
                if usize::from(hit.instrument_slot) == slot && old_pads & (1 << hit.voice) != 0)
        };
        for queue in &mut self.delayed_link_events {
            for entry in queue.iter_mut() {
                drop_presses(
                    &mut entry.events.keys,
                    |event| matches!(event, KeyEvent::Press(press) if on_old_pad(&press.sound)),
                );
            }
            queue.retain(|entry| !entry.events.is_empty());
        }
        self.drop_arp_notes(|press| on_old_pad(&press.sound));
        let Ok(slot) = u8::try_from(slot) else {
            return;
        };
        let mut released = super::modulation::RoutedMusicalEvents::default();
        for pad in (0..8).filter(|pad| old_pads & (1 << pad) != 0) {
            self.held_keys.release_pad(slot, pad, &mut released);
        }
        self.pending_note_offs.extend(released);
    }

    pub(super) fn handle_sample_assignment_grid_press(
        &mut self,
        slot: usize,
        sample_slot: usize,
        x: usize,
        y: usize,
    ) {
        let before = self.tile_pads(slot);
        self.stamp_sample_tiles(slot, sample_slot, x, y);
        self.release_restamped_pads(slot, &before);
    }

    pub(super) fn handle_drum_assignment_grid_press(
        &mut self,
        slot: usize,
        voice: u8,
        x: usize,
        y: usize,
    ) {
        let before = self.tile_pads(slot);
        self.stamp_drum_tiles(slot, voice, x, y);
        self.release_restamped_pads(slot, &before);
    }

    fn stamp_sample_tiles(&mut self, slot: usize, sample_slot: usize, x: usize, y: usize) {
        let Some(levels_enabled) = self
            .instruments
            .get(slot)
            .map(|instrument| instrument.sample_velocity_levels_enabled)
        else {
            return;
        };
        let mut stamp = self.tile_stamp(slot);
        stamp.level = stamp.level.filter(|_| levels_enabled);
        let (tiles, line) = self.stamp_line_tiles(x, y);
        let Some(instrument) = self.instruments.get_mut(slot).filter(|_| !tiles.is_empty()) else {
            return;
        };
        let clear = toggle_pad_stamps(
            &mut instrument.sample_assignments,
            &tiles,
            sample_slot,
            &stamp,
        );
        self.show_stamp_toast(
            clear,
            line,
            Some(format!("S{}", sample_slot + 1)),
            tune_stamp_text(&stamp, stamp.level.as_deref()),
        );
        self.mark_config_dirty();
    }

    fn stamp_drum_tiles(&mut self, slot: usize, voice: u8, x: usize, y: usize) {
        let mut stamp = self.tile_stamp(slot);
        let levels_enabled = self
            .instruments
            .get(slot)
            .is_some_and(|instrument| instrument.drum_pads.velocity_levels_enabled);
        stamp.level = stamp.level.filter(|_| levels_enabled);
        let (tiles, line) = self.stamp_line_tiles(x, y);
        let Some(instrument) = self
            .instruments
            .get_mut(slot)
            .filter(|instrument| instrument.kind == InstrumentType::Drum && !tiles.is_empty())
        else {
            return;
        };
        let clear = toggle_pad_stamps(
            &mut Arc::make_mut(&mut instrument.drum_pads).assignments,
            &tiles,
            usize::from(voice),
            &stamp,
        );
        self.show_stamp_toast(
            clear,
            line,
            Some(format!("V{}", voice + 1)),
            tune_stamp_text(&stamp, stamp.level.as_deref()),
        );
        self.mark_config_dirty();
    }

    /// The tiles a press stamps and, for a whole row or column, that line's toast word.
    pub(super) fn stamp_line_tiles(
        &self,
        x: usize,
        y: usize,
    ) -> (Vec<(usize, usize)>, Option<&'static str>) {
        if x >= GRID_WIDTH || y >= GRID_HEIGHT {
            (Vec::new(), None)
        } else if self.display.ui.combined_modifier_held {
            ((0..GRID_HEIGHT).map(|row| (x, row)).collect(), Some("col"))
        } else if self.display.ui.shift_held {
            (
                (0..GRID_WIDTH).map(|column| (column, y)).collect(),
                Some("row"),
            )
        } else {
            (vec![(x, y)], None)
        }
    }

    /// A line toast names the line instead of the slot, so `row -24 +100c Base` still fits.
    pub(super) fn show_stamp_toast(
        &mut self,
        cleared: bool,
        line: Option<&str>,
        slot: Option<String>,
        stamp: String,
    ) {
        let message = if cleared {
            line.map_or_else(|| "Cleared".into(), |line| format!("Cleared {line}"))
        } else {
            match line.map(str::to_owned).or(slot) {
                Some(target) => format!("{target} {stamp}"),
                None => stamp,
            }
        };
        self.show_toast(message);
    }
}

/// Clears the pressed tiles when each already carries the stamp, else replaces them with it;
/// returns whether the press cleared.
pub(super) fn toggle_tile_stamps<T>(
    assignments: &mut Vec<T>,
    tiles: &[(usize, usize)],
    tile_of: impl Fn(&T) -> Option<(usize, usize)>,
    carries_stamp: impl Fn(&T, usize, usize) -> bool,
    stamped: impl Fn(usize, usize) -> T,
) -> bool {
    let clear = tiles.iter().all(|&(x, y)| {
        assignments
            .iter()
            .any(|assignment| carries_stamp(assignment, x, y))
    });
    assignments.retain(|assignment| !tile_of(assignment).is_some_and(|tile| tiles.contains(&tile)));
    if !clear {
        assignments.extend(tiles.iter().map(|&(x, y)| stamped(x, y)));
    }
    clear
}

/// Assigns `pad` to `tiles` with `stamp`'s values, or clears them when each already carries it;
/// true when it cleared them.
fn toggle_pad_stamps(
    assignments: &mut Vec<NativePadAssignment>,
    tiles: &[(usize, usize)],
    pad: usize,
    stamp: &NativeTileStamp,
) -> bool {
    let stamped = |x: usize, y: usize| NativePadAssignment {
        x,
        y,
        pad,
        level: stamp.level.clone(),
        tune_semis: stamp.tune_semis,
        tune_cents: stamp.tune_cents,
    };
    toggle_tile_stamps(
        assignments,
        tiles,
        |assignment| Some((assignment.x, assignment.y)),
        |assignment, x, y| *assignment == stamped(x, y),
        stamped,
    )
}

fn tune_stamp_text(stamp: &NativeTileStamp, level: Option<&str>) -> String {
    let level = level_toast_name(level);
    format!("{:+} {:+}c {level}", stamp.tune_semis, stamp.tune_cents)
}

/// A stamp's saved level as its toast shows it.
fn level_toast_name(level: Option<&str>) -> &'static str {
    match level {
        Some("high") => "High",
        Some("medium") => "Med",
        Some("low") => "Low",
        _ => "Base",
    }
}
