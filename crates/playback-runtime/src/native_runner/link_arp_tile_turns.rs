use super::held_keys::KeyEvent;
use super::modulation::RoutedMusicalEvents;
use super::{ArpMode, InstrumentType, NativeInstrumentSlot, NativeLinkLayer, NativeRunner};

impl NativeRunner {
    /// A Drum or Sampler tile plays through the Arp as it was pressed, so its release goes on to
    /// end it, and the layer's Arp turns of its key that would land with or after the release no
    /// longer play.
    pub(super) fn pass_tile_releases(
        &mut self,
        layer_index: usize,
        delay_steps: u8,
        instruments: &[NativeInstrumentSlot],
        keys: &[KeyEvent],
        routed: &mut RoutedMusicalEvents,
    ) {
        for event in keys.iter().filter(|event| tile_release(event, instruments)) {
            routed.keys.push(event.clone());
            if let Some(queue) = self.delayed_link_events.get_mut(layer_index) {
                let released_at = u16::from(delay_steps);
                for entry in queue
                    .iter_mut()
                    .filter(|entry| entry.remaining_steps >= released_at)
                {
                    entry.events.keys.retain(|waiting| !lets_go(event, waiting));
                }
                queue.retain(|entry| !entry.events.is_empty());
            }
        }
    }
}

/// Drops from `due`, the queued notes layer `layer_index` plays on this step, every Arp turn of a
/// Drum or Sampler key the step's own `step` notes let go of: the release plays first, so the
/// turn would sound after it with nothing left to end it.
pub(super) fn drop_turns_let_go(
    link: &NativeLinkLayer,
    instruments: &[NativeInstrumentSlot],
    due: &mut RoutedMusicalEvents,
    step: &RoutedMusicalEvents,
) {
    if link.arp.mode == ArpMode::None {
        return;
    }
    for release in step
        .keys
        .iter()
        .filter(|event| tile_release(event, instruments))
    {
        due.keys.retain(|waiting| !lets_go(release, waiting));
    }
}

fn tile_release(event: &KeyEvent, instruments: &[NativeInstrumentSlot]) -> bool {
    matches!(event, KeyEvent::Release { slot, .. } if plays_tiles(instruments, *slot))
}

/// Whether `release` lets go of the key `waiting` presses: on a Sampler an Off names no pad, so
/// it lets go of its pitch on every pad.
fn lets_go(release: &KeyEvent, waiting: &KeyEvent) -> bool {
    let (
        KeyEvent::Release {
            slot, pitch, pad, ..
        },
        KeyEvent::Press(press),
    ) = (release, waiting)
    else {
        return false;
    };
    (press.slot, press.pitch) == (*slot, *pitch)
        && pad.is_none_or(|pad| press.sound.pad() == Some(pad))
}

fn plays_tiles(instruments: &[NativeInstrumentSlot], slot: u8) -> bool {
    instruments
        .get(usize::from(slot))
        .is_some_and(|instrument| {
            matches!(
                instrument.kind,
                InstrumentType::Drum | InstrumentType::Sampler
            )
        })
}
