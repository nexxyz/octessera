use super::{trigger_probability_allows, LayerTicks, LinkRoutingInput, NativeRunner, ScanMode};
use crate::native_runner::link_routing::drop_due_presses_released_by;
use crate::native_runner::modulation::sampler::release_pad;
use crate::native_runner::scan_lanes::scan_lane;
use crate::native_runner::{RoutedMusicalEvents, ScanLanes};
use platform_core::{MusicalEvent, NativeBehaviorState, TileTriggerIntent};

pub(in crate::native_runner) type ModulationUpdates = Vec<(usize, Vec<TileTriggerIntent>)>;

impl NativeRunner {
    /// Steps every due layer into `layer_ticks`, the selected layer first, and returns each
    /// step's intents for runtime modulation.
    pub(super) fn advance_layers(
        &mut self,
        layer_ticks: &mut [LayerTicks],
    ) -> Result<ModulationUpdates, String> {
        let mut modulation_updates = Vec::new();
        let active = self.active_layer_index;
        let others = (0..layer_ticks.len()).filter(|index| *index != active);
        for index in std::iter::once(active).chain(others) {
            if let Some(ticks) = layer_ticks.get_mut(index) {
                self.advance_layer(index, ticks, &mut modulation_updates)?;
            }
        }
        Ok(modulation_updates)
    }

    fn advance_layer(
        &mut self,
        index: usize,
        ticks: &mut LayerTicks,
        modulation_updates: &mut ModulationUpdates,
    ) -> Result<(), String> {
        let step_pulses = self.step_pulses_for_layer(index);
        if self.transport.layer_pulse_accumulators[index] < step_pulses {
            return Ok(());
        }
        // The selected layer's engine follows every edit at once; another one takes its Link and
        // sound at its own steps.
        let idle = index != self.active_layer_index && self.inactive_layer_is_idle(index);
        if !idle && index != self.active_layer_index {
            let profile = self.interpretation_profile_for_layer(index);
            let mapping = self.mapping_config_for_layer(index);
            let engine = &mut self.layers[index].engine;
            engine.set_global_sound(self.global_sound.clone());
            engine.set_interpretation_profile(profile);
            engine.set_mapping_config(mapping);
        }
        let transpose_offset = self.play_transpose_offset_for_layer(index);
        while self.transport.layer_pulse_accumulators[index] >= step_pulses {
            self.transport.layer_pulse_accumulators[index] -= step_pulses;
            let offset = self.swing_offset_nanos(self.transport.layer_pulse_accumulators[index]);
            let (events, intents) = if idle {
                (self.idle_layer_step(index), Vec::new())
            } else {
                self.layer_step(index, transpose_offset)?
            };
            ticks.push((offset, events));
            modulation_updates.push((index, intents));
        }
        Ok(())
    }

    /// One step of layer `index`: a drain waiting for it lands first, so the step plays what is
    /// lit after it, then the engine steps, then the layer's queued notes due now and the step's
    /// own notes follow. Returns them with the step's intents for runtime modulation.
    pub(in crate::native_runner) fn layer_step(
        &mut self,
        index: usize,
        transpose_offset: i8,
    ) -> Result<(RoutedMusicalEvents, Vec<TileTriggerIntent>), String> {
        let mut events = self.take_layer_drain(index);
        let mut rng = self.probability_rng(index);
        let bpm = self.clock_bpm() as f32;
        let layer = &mut self.layers[index];
        let (link, probability_map) = (&layer.link, &layer.trigger_probability_map);
        let tick = layer.engine.tick_filtered(bpm, |intent| {
            trigger_probability_allows(Some(link), Some(probability_map), &mut rng, intent)
        })?;
        self.store_probability_rng(index, rng);
        self.count_layer_step(index);
        let mut due = self.take_due_link_events(index);
        self.forget_previews_struck_by(index, &tick.events, &tick.event_intents);
        let step = self.route_events_with_link_timing(
            index,
            LinkRoutingInput {
                events: tick.events,
                event_intents: &tick.event_intents,
                transpose_offset,
            },
        )?;
        drop_due_presses_released_by(&mut due, &step);
        self.drop_releases_struck_by_landing(index, &due);
        events.extend(due);
        events.extend(step);
        Ok((events, tick.mapped_intents))
    }

    /// A key the line strikes is the line's note now, so a Note Preview finger-up of the same key,
    /// its pitch on the same sample pad, or in mono lanes of the same lane, no longer ends it. The
    /// step's note-ons count as struck before Delay and the Arp time them, as a release does.
    fn forget_previews_struck_by(
        &mut self,
        index: usize,
        events: &[MusicalEvent],
        intents: &[Option<TileTriggerIntent>],
    ) {
        if !events
            .iter()
            .any(|event| matches!(event, MusicalEvent::NoteOn { .. }))
        {
            return;
        }
        let Some(layer) = self.layers.get_mut(index) else {
            return;
        };
        let instruments = &self.instruments;
        let pad = |channel: u8, note: u8, intent: &TileTriggerIntent| {
            release_pad(instruments, intent, channel, note)
        };
        // In mono lanes the line's note-on replaces the lane's note, whatever its pitch or pad.
        let link = &layer.link;
        let mono = link.scan_mode == ScanMode::Scanning && link.scan_lanes == ScanLanes::Mono;
        let same_lane = |a: &TileTriggerIntent, b: &TileTriggerIntent| {
            mono && scan_lane(link, a) == scan_lane(link, b)
        };
        layer.engine.forget_previews(|off, previewed| {
            let MusicalEvent::NoteOff { channel, note } = *off else {
                return false;
            };
            let previewed_pad = pad(channel, note, previewed);
            events
                .iter()
                .zip(intents)
                .any(|(event, intent)| match (event, intent) {
                    (
                        MusicalEvent::NoteOn {
                            channel: slot,
                            note: pitch,
                            ..
                        },
                        Some(intent),
                    ) => {
                        *slot == channel
                            && (same_lane(intent, previewed)
                                || *pitch == note && pad(channel, note, intent) == previewed_pad)
                    }
                    _ => false,
                })
        });
    }

    /// Ends the Note Preview notes tile `x`, `y` pressed on every layer but `releasing_layer`,
    /// whose engine takes the finger-up itself: the finger-up still belongs to the layer that
    /// took the press after a layer switch, and to every layer when a Play page takes it.
    pub(in crate::native_runner) fn end_previews_of_tile(
        &mut self,
        x: usize,
        y: usize,
        releasing_layer: Option<usize>,
    ) -> Result<(), String> {
        for index in (0..self.layers.len()).filter(|index| Some(*index) != releasing_layer) {
            let offs = self.layers[index].engine.take_previews_of(x, y);
            if offs.is_empty() {
                continue;
            }
            let (events, intents): (Vec<_>, Vec<_>) = offs
                .into_iter()
                .map(|(off, intent)| (off, Some(intent)))
                .unzip();
            let transpose_offset = self.play_transpose_offset_for_layer(index);
            let mut routed = self.route_events_with_link_timing(
                index,
                LinkRoutingInput {
                    events,
                    event_intents: &intents,
                    transpose_offset,
                },
            )?;
            self.sound_keys(&mut routed);
            self.transpose.pending_note_offs.extend(routed);
        }
        Ok(())
    }

    /// A `none` layer that does not scan renders an empty grid that never changes, so its ticks
    /// yield no intents, draw no probability and route nothing.
    fn inactive_layer_is_idle(&self, index: usize) -> bool {
        self.layers.get(index).is_some_and(|layer| {
            matches!(layer.engine.state(), NativeBehaviorState::None(_))
                && layer.link.scan_mode != ScanMode::Scanning
        })
    }

    fn idle_layer_step(&mut self, index: usize) -> RoutedMusicalEvents {
        let mut events = self.take_layer_drain(index);
        self.layers[index].engine.advance_interpretation_tick();
        self.count_layer_step(index);
        let due = self.take_due_link_events(index);
        self.drop_releases_struck_by_landing(index, &due);
        events.extend(due);
        events
    }

    fn count_layer_step(&mut self, index: usize) {
        if let Some(layer_tick) = self.transport.layer_ticks.get_mut(index) {
            *layer_tick = layer_tick.saturating_add(1);
            if index == self.active_layer_index {
                self.transport.tick = *layer_tick;
            }
        }
    }

    /// Lands each step's modulation in order. A drain it reaches waits for its layer's next
    /// step: the step's own notes sound after their modulation, so a drain now would miss them.
    pub(in crate::native_runner) fn apply_step_modulation(
        &mut self,
        modulation_updates: ModulationUpdates,
    ) {
        self.transport.step_modulation = true;
        for (index, mapped_intents) in modulation_updates {
            self.apply_runtime_modulation(&mapped_intents, index);
        }
        self.transport.step_modulation = false;
    }
}
