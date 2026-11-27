//! Note Preview on a scan: a press plays its tile's notes at once, and since the line, not the lit
//! tile, holds a scan's notes, the press's finger-up ends them.

use super::NativeLayerEngine;
use crate::behavior::DeviceInput;
use crate::interpretation::TileTriggerIntent;
use crate::mapping::MappingResult;
use crate::MusicalEvent;

impl NativeLayerEngine {
    /// Remembers a previewed press's notes on a scan and adds a tile's remembered note-offs to its
    /// finger-up unless the release plays them, which a step-quantized Keys tile's does not. A
    /// finger-up takes them whether or not its release maps now, as after Note Preview turned off
    /// or scanning stopped, so each finger-up plays its own press's Offs.
    pub(super) fn end_scan_preview_on_finger_up(
        &mut self,
        input: &DeviceInput,
        scanning: bool,
        mapped: &mut Option<MappingResult>,
    ) {
        match *input {
            DeviceInput::GridPress { x, y } => {
                let Some(mapped) = mapped.as_ref().filter(|_| scanning) else {
                    return;
                };
                for (event, intent) in mapped.events.iter().zip(&mapped.event_intents) {
                    if let MusicalEvent::NoteOn { channel, note, .. } = *event {
                        let intent = TileTriggerIntent {
                            kind: crate::TileTriggerKind::Deactivate,
                            ..intent.clone()
                        };
                        let off = MusicalEvent::NoteOff { channel, note };
                        self.previewed.push(((x, y), off, intent));
                    }
                }
            }
            DeviceInput::GridRelease { x, y } => {
                for (off, intent) in self.take_previews_of(x, y) {
                    let mapped = mapped.get_or_insert_with(MappingResult::default);
                    if !mapped.events.contains(&off) {
                        mapped.events.push(off);
                        mapped.event_intents.push(intent);
                    }
                }
            }
            _ => {}
        }
    }

    /// Takes the finger-up Offs of a Note Preview press of tile `x`, `y`, each with its intent, for
    /// a finger-up that reaches this layer some other way, as after a layer switch.
    pub fn take_previews_of(
        &mut self,
        x: usize,
        y: usize,
    ) -> Vec<(MusicalEvent, TileTriggerIntent)> {
        let mut taken = Vec::new();
        self.previewed.retain(|(tile, off, intent)| {
            if *tile != (x, y) {
                return true;
            }
            taken.push((off.clone(), intent.clone()));
            false
        });
        taken
    }
}
