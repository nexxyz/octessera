use super::held_keys::Sound;
use super::link_events::LinkEvent;
use super::pad::Pad;
use super::pad_assignment::NativePadAssignment;
use super::tick_keys::drop_presses;
use super::{NativePadStamp, NativeRunner, GRID_HEIGHT, GRID_WIDTH};
use crate::native_runner::InstrumentType;
use std::sync::Arc;

impl NativeRunner {
    pub(super) fn fast_pad_stamp_key(&mut self, slot: usize, key: &str, field: &str) -> bool {
        let number = self.menu.number_for_key(key);
        let level = self.menu.value_for_key(key);
        let Some(stamp) = self
            .instruments
            .get_mut(slot)
            .map(|instrument| &mut instrument.pad_stamp)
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

    pub(super) fn pad_stamp(&self, slot: usize) -> NativePadStamp {
        self.instruments
            .get(slot)
            .map(|instrument| instrument.pad_stamp.clone())
            .unwrap_or_default()
    }

    /// The sample slot or kit voice each pad of a Drum or Sampler `slot` plays, by pad index.
    pub(super) fn pad_voices(&self, slot: usize) -> [Option<u8>; GRID_WIDTH * GRID_HEIGHT] {
        let mut voices = [None; GRID_WIDTH * GRID_HEIGHT];
        let Some(instrument) = self.instruments.get(slot) else {
            return voices;
        };
        for assignment in instrument.pad_assignments() {
            voices[assignment.pad.index()] = Some(assignment.voice as u8);
        }
        voices
    }

    /// A pad assigned another voice, or cleared, no longer releases its old voice, so the keys
    /// `slot` holds on that old voice end now, and every press of it still waiting for a Delay
    /// and every Arp turn on it go, whatever pad queued them: they could otherwise sound on a
    /// voice no release names any more.
    fn release_restamped_pads(&mut self, slot: usize, before: &[Option<u8>]) {
        let after = self.pad_voices(slot);
        let old_voices = before
            .iter()
            .zip(&after)
            .filter(|(before, after)| before.is_some() && before != after)
            .filter_map(|(before, _)| *before)
            .fold(0_u16, |voices, voice| voices | 1 << voice);
        let on_old_voice = |sound: &Sound| {
            matches!(sound, Sound::Drum(hit) | Sound::Sample(hit)
                if usize::from(hit.instrument_slot) == slot && old_voices & (1 << hit.voice) != 0)
        };
        for queue in &mut self.delayed_link_events {
            for entry in queue.iter_mut() {
                drop_presses(
                    &mut entry.events,
                    LinkEvent::is_control,
                    |event| matches!(event, LinkEvent::Press(press) if on_old_voice(&press.sound)),
                );
            }
            queue.retain(|entry| !entry.events.is_empty());
        }
        self.drop_arp_notes(|press| on_old_voice(&press.sound));
        let Ok(slot) = u8::try_from(slot) else {
            return;
        };
        let mut released = super::modulation::RoutedMusicalEvents::default();
        for voice in (0..8).filter(|voice| old_voices & (1 << voice) != 0) {
            self.held_keys.release_pad_voice(slot, voice, &mut released);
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
        let before = self.pad_voices(slot);
        self.stamp_sample_pads(slot, sample_slot, x, y);
        self.release_restamped_pads(slot, &before);
    }

    pub(super) fn handle_drum_assignment_grid_press(
        &mut self,
        slot: usize,
        voice: u8,
        x: usize,
        y: usize,
    ) {
        let before = self.pad_voices(slot);
        self.stamp_drum_pads(slot, voice, x, y);
        self.release_restamped_pads(slot, &before);
    }

    fn stamp_sample_pads(&mut self, slot: usize, sample_slot: usize, x: usize, y: usize) {
        let Some(levels_enabled) = self
            .instruments
            .get(slot)
            .map(|instrument| instrument.sample_velocity_levels_enabled)
        else {
            return;
        };
        let mut stamp = self.pad_stamp(slot);
        stamp.level = stamp.level.filter(|_| levels_enabled);
        let (pads, line) = self.stamp_line_pads(x, y);
        let Some(instrument) = self.instruments.get_mut(slot).filter(|_| !pads.is_empty()) else {
            return;
        };
        let clear = toggle_stamps(
            &mut instrument.sample_assignments,
            stamp_pads(pads, sample_slot, &stamp),
            |assigned| assigned.pad,
        );
        self.show_stamp_toast(
            clear,
            line,
            Some(format!("S{}", sample_slot + 1)),
            tune_stamp_text(&stamp, stamp.level.as_deref()),
        );
        self.mark_config_dirty();
    }

    fn stamp_drum_pads(&mut self, slot: usize, voice: u8, x: usize, y: usize) {
        let mut stamp = self.pad_stamp(slot);
        let levels_enabled = self
            .instruments
            .get(slot)
            .is_some_and(|instrument| instrument.drum_pads.velocity_levels_enabled);
        stamp.level = stamp.level.filter(|_| levels_enabled);
        let (pads, line) = self.stamp_line_pads(x, y);
        let Some(instrument) = self
            .instruments
            .get_mut(slot)
            .filter(|instrument| instrument.kind == InstrumentType::Drum && !pads.is_empty())
        else {
            return;
        };
        let clear = toggle_stamps(
            &mut Arc::make_mut(&mut instrument.drum_pads).assignments,
            stamp_pads(pads, usize::from(voice), &stamp),
            |assigned| assigned.pad,
        );
        self.show_stamp_toast(
            clear,
            line,
            Some(format!("V{}", voice + 1)),
            tune_stamp_text(&stamp, stamp.level.as_deref()),
        );
        self.mark_config_dirty();
    }

    /// The pads a press stamps, as `stamp_line_tiles` has their tiles.
    pub(super) fn stamp_line_pads(&self, x: usize, y: usize) -> (Vec<Pad>, Option<&'static str>) {
        let (tiles, line) = self.stamp_line_tiles(x, y);
        let pads = tiles.into_iter().map(|(x, y)| Pad::of_tile(x, y));
        (pads.collect(), line)
    }
}

/// Clears the places of `stamped` when each already carries its stamp, else assigns them these;
/// returns whether the press cleared.
pub(super) fn toggle_stamps<T: PartialEq, P: PartialEq>(
    assignments: &mut Vec<T>,
    stamped: Vec<T>,
    place_of: impl Fn(&T) -> P,
) -> bool {
    let clear = stamped.iter().all(|stamp| assignments.contains(stamp));
    assignments.retain(|assigned| {
        !stamped
            .iter()
            .any(|stamp| place_of(stamp) == place_of(assigned))
    });
    if !clear {
        assignments.extend(stamped);
    }
    clear
}

/// `voice` on each of `pads`, with `stamp`'s values.
fn stamp_pads(pads: Vec<Pad>, voice: usize, stamp: &NativePadStamp) -> Vec<NativePadAssignment> {
    pads.into_iter()
        .map(|pad| NativePadAssignment {
            pad,
            voice,
            level: stamp.level.clone(),
            tune_semis: stamp.tune_semis,
            tune_cents: stamp.tune_cents,
        })
        .collect()
}

fn tune_stamp_text(stamp: &NativePadStamp, level: Option<&str>) -> String {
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
