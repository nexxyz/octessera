use crate::behavior::{BehaviorContext, BehaviorRenderModel, DeviceInput, StepPhase};
use crate::behavior_random::{LayerRandom, RandomSeed};
use crate::behaviors::{NativeBehavior, NativeBehaviorState};
use crate::grid::{GRID_HEIGHT, GRID_WIDTH};
use crate::interpretation::{
    interpret_grid_with_marker_authority, interpret_scan_step, GridSnapshot, InterpretationProfile,
    TileTriggerIntent, TriggerMarkerAuthority,
};
use crate::interpretation_scan::scan_line;
use crate::mapping::{
    activate_tile_for_note, map_intents_to_musical_events, MappingConfig, MappingResult,
    TriggerAction,
};
use crate::transforms::{apply_global_sound, GlobalSoundConfig};
use crate::MusicalEvent;
use serde_json::Value;

#[derive(Clone, Debug, PartialEq)]
pub struct NativeLayerEngineConfig {
    pub behavior: NativeBehavior,
    pub behavior_config: Value,
    pub interpretation_profile: InterpretationProfile,
    pub mapping_config: MappingConfig,
    pub global_sound: GlobalSoundConfig,
    pub layer_index: usize,
    pub random_seed: Option<RandomSeed>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NativeTickResult {
    pub events: Vec<MusicalEvent>,
    pub emitted_events: Vec<MusicalEvent>,
    pub mapped_intents: Vec<TileTriggerIntent>,
    pub event_intents: Vec<Option<TileTriggerIntent>>,
    pub model: BehaviorRenderModel,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NativeInputResult {
    pub events: Vec<MusicalEvent>,
    pub emitted_events: Vec<MusicalEvent>,
    pub mapped_intents: Vec<TileTriggerIntent>,
    pub event_intents: Vec<Option<TileTriggerIntent>>,
    pub model: BehaviorRenderModel,
}

pub struct NativeLayerEngine {
    behavior: NativeBehavior,
    state: NativeBehaviorState,
    interpretation_profile: InterpretationProfile,
    mapping_config: MappingConfig,
    global_sound: GlobalSoundConfig,
    tick: usize,
    random: LayerRandom,
    step_phase: StepPhase,
    /// The tiles under the scan bar at its last step, one per bar position.
    scan_bar: [bool; SCAN_BAR_LEN],
    /// The grid before the first press since the last step that played nothing at once, so the
    /// next step plays what the presses changed.
    unplayed_before: Option<GridSnapshot>,
    /// The note-offs that end what a Note Preview press on a scan played, with the tile pressed:
    /// the line holds a scan's notes, so a previewed note ends when the finger lets go.
    previewed: Vec<((usize, usize), MusicalEvent, TileTriggerIntent)>,
}

impl NativeLayerEngine {
    pub fn new(config: NativeLayerEngineConfig) -> Result<Self, String> {
        let mut random = LayerRandom::for_seed(config.random_seed);
        let behavior = config.behavior;
        let behavior_config = config.behavior_config.clone();
        let state = random.scope(|| behavior.init(behavior_config))?;
        let mut engine = Self::from_state(config, state)?;
        engine.random = random;
        Ok(engine)
    }

    pub fn from_serialized_state(
        config: NativeLayerEngineConfig,
        state: Value,
    ) -> Result<Self, String> {
        let mut random = LayerRandom::for_seed(config.random_seed);
        let state = random.scope(|| config.behavior.deserialize(state))?;
        let mut engine = Self::from_state(config, state)?;
        engine.random = random;
        Ok(engine)
    }

    fn from_state(
        config: NativeLayerEngineConfig,
        state: NativeBehaviorState,
    ) -> Result<Self, String> {
        Ok(Self {
            behavior: config.behavior,
            state,
            interpretation_profile: config.interpretation_profile,
            mapping_config: config.mapping_config,
            global_sound: config.global_sound,
            tick: 0,
            random: LayerRandom::for_seed(config.random_seed),
            step_phase: StepPhase::Stopped,
            scan_bar: [false; SCAN_BAR_LEN],
            unplayed_before: None,
            previewed: Vec::new(),
        })
    }

    pub fn serialized_state(&self) -> Result<Value, String> {
        self.behavior.serialize(&self.state)
    }

    pub fn capture_persistence_state(&self) -> (NativeBehavior, NativeBehaviorState) {
        (self.behavior, self.state.clone())
    }

    pub fn on_input(
        &mut self,
        input: DeviceInput,
        bpm: f32,
    ) -> Result<BehaviorRenderModel, String> {
        Ok(self.on_input_with_events(input, bpm)?.model)
    }

    pub fn on_input_with_events(
        &mut self,
        input: DeviceInput,
        bpm: f32,
    ) -> Result<NativeInputResult, String> {
        self.on_input_with_events_filtered(input, bpm, |_| true)
    }

    pub fn on_input_with_events_filtered(
        &mut self,
        input: DeviceInput,
        bpm: f32,
        mut filter_intent: impl FnMut(&TileTriggerIntent) -> bool,
    ) -> Result<NativeInputResult, String> {
        let before = self.behavior.render_model(&self.state)?;
        let marker_authority = match &input {
            DeviceInput::GridPress { x, y } if *x < GRID_WIDTH && *y < GRID_HEIGHT => {
                TriggerMarkerAuthority::FreshInput { x: *x, y: *y }
            }
            _ => TriggerMarkerAuthority::Unmarked,
        };
        let grid_input = matches!(
            input,
            DeviceInput::GridPress { .. } | DeviceInput::GridRelease { .. }
        )
        .then(|| input.clone());
        let mut context = BehaviorContext::new(bpm);
        context.step_phase = self.step_phase;
        let behavior = self.behavior;
        let state = self.state.clone();
        self.state = self
            .random
            .scope(|| behavior.on_input(state, input, &mut context))?;
        let after = self.behavior.render_model(&self.state)?;
        // Note Preview: a press or release plays its tile's change at once, scanning or not. Keys
        // and the Looper play their presses as their own events while they play directly.
        let scanning = self.interpretation_profile.scans();
        let plays_now = self.interpretation_profile.event.enabled
            || (self.behavior.plays_its_presses() && !scanning);
        if !plays_now && !scanning && self.unplayed_before.is_none() {
            self.unplayed_before = Some(to_snapshot(&before));
        }
        let mut mapped = if plays_now {
            let mut profile = self.interpretation_profile.clone();
            profile.state.enabled = false;
            let intents = interpret_grid_with_marker_authority(
                &to_snapshot(&before),
                &to_snapshot(&after),
                &profile,
                marker_authority,
                false,
            );
            let intents = intents
                .into_iter()
                .filter(|intent| filter_intent(intent))
                .collect::<Vec<_>>();
            Some(map_intents_to_musical_events(
                &intents,
                &self.mapping_config,
            ))
        } else {
            None
        };
        if let (Some(mapped), Some(input), true) = (mapped.as_mut(), &grid_input, scanning) {
            self.end_scan_preview_on_finger_up(input, mapped);
        }
        let emitted_events = context.emitted_events;
        let (events, event_intents) = self.finalize_events(&emitted_events, mapped.as_ref())?;
        let mapped_intents = mapped.map(|mapped| mapped.intents).unwrap_or_default();
        Ok(NativeInputResult {
            events,
            emitted_events,
            mapped_intents,
            event_intents,
            model: after,
        })
    }

    /// Remembers a previewed press's notes on a scan, and on that tile's finger-up adds their
    /// note-offs to what the release plays, unless the release plays them itself, as a Keys or
    /// Looper tile that goes dark at once does. A step-quantized Keys tile goes dark only at the
    /// next step, where the scan plays no Off for it.
    fn end_scan_preview_on_finger_up(&mut self, input: &DeviceInput, mapped: &mut MappingResult) {
        match *input {
            DeviceInput::GridPress { x, y } => {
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

    /// Forgets the finger-up Offs, each with the intent of its pressed tile, that `struck` says
    /// end a key the line has since struck: that note is the line's now.
    pub fn forget_previews(&mut self, struck: impl Fn(&MusicalEvent, &TileTriggerIntent) -> bool) {
        self.previewed
            .retain(|(_, off, intent)| !struck(off, intent));
    }

    pub fn tick(&mut self, bpm: f32) -> Result<NativeTickResult, String> {
        self.tick_filtered(bpm, |_| true)
    }

    pub fn tick_filtered(
        &mut self,
        bpm: f32,
        mut filter_intent: impl FnMut(&TileTriggerIntent) -> bool,
    ) -> Result<NativeTickResult, String> {
        let before = self.behavior.render_model(&self.state)?;
        let page_before = self.state.page_in_view();
        let mut context = BehaviorContext::new(bpm);
        let behavior = self.behavior;
        let state = self.state.clone();
        self.state = self
            .random
            .scope(|| behavior.on_tick(state, &mut context))?;
        let after = self.behavior.render_model(&self.state)?;

        let scanning = self.interpretation_profile.scans();
        // A new page's first lit column is a downbeat, not a Hold; the old page's Offs still go.
        let page_turned = scanning && self.state.page_in_view() != page_before;
        let stable = page_turned
            || (scanning || self.behavior.reports_stable_tiles())
                && self.mapping_config.stable.action != TriggerAction::None;
        let next = to_snapshot(&after);
        let intents = if scanning {
            let profile = &self.interpretation_profile;
            let intents = interpret_scan_step(&self.scan_bar, &next, self.tick, profile, stable);
            self.remember_scan_bar(&next);
            intents
        } else {
            let previous = to_snapshot(&before);
            let intents = interpret_grid_with_marker_authority(
                &previous,
                &next,
                &self.interpretation_profile,
                TriggerMarkerAuthority::FreshTick,
                stable,
            );
            match self.unplayed_before.take() {
                Some(unplayed) => unplayed_presses::fold_unplayed_presses(
                    &unplayed,
                    &previous,
                    &next,
                    &self.interpretation_profile,
                    stable,
                    intents,
                ),
                None => intents,
            }
        };
        let intents = intents
            .into_iter()
            .map(|mut intent| {
                if page_turned && intent.kind == crate::TileTriggerKind::Stable {
                    intent.kind = crate::TileTriggerKind::Activate;
                }
                intent
            })
            .filter(|intent| filter_intent(intent))
            .collect::<Vec<_>>();
        self.tick = self.tick.saturating_add(1);
        let mapped = map_intents_to_musical_events(&intents, &self.mapping_config);
        let emitted_events = context.emitted_events;
        let (events, event_intents) = self.finalize_events(&emitted_events, Some(&mapped))?;

        Ok(NativeTickResult {
            emitted_events,
            events,
            mapped_intents: mapped.intents,
            event_intents,
            model: after,
        })
    }

    pub fn model(&self) -> Result<BehaviorRenderModel, String> {
        self.behavior.render_model(&self.state)
    }

    pub fn set_mapping_config(&mut self, mapping_config: MappingConfig) {
        self.mapping_config = mapping_config;
    }

    pub fn set_interpretation_profile(&mut self, interpretation_profile: InterpretationProfile) {
        if !interpretation_profile.scans() || !interpretation_profile.event.enabled {
            self.previewed.clear();
        }
        self.interpretation_profile = interpretation_profile;
    }

    /// Stores the tiles under the bar at this step, position by position, for the next step to
    /// compare with, whichever section or way the bar moves next.
    fn remember_scan_bar(&mut self, next: &GridSnapshot) {
        let strategy = &self.interpretation_profile.state.tick;
        let line = scan_line(next.width, next.height, self.tick, strategy);
        for (seen, tile) in self.scan_bar.iter_mut().zip(line) {
            *seen = next.tiles.get(tile).copied().unwrap_or(false);
        }
    }

    pub fn set_global_sound(&mut self, global_sound: GlobalSoundConfig) {
        self.global_sound = global_sound;
    }

    /// The tiles under the scan bar at the step that sounded last, before the first step those it
    /// plays first; none when the layer does not scan.
    pub fn shown_scan_line(&self) -> impl Iterator<Item = usize> {
        let tiles = if self.interpretation_profile.scans() {
            scan_line(
                GRID_WIDTH,
                GRID_HEIGHT,
                self.tick.saturating_sub(1),
                &self.interpretation_profile.state.tick,
            )
        } else {
            Vec::new()
        };
        tiles.into_iter()
    }

    /// Keeps the scan line where `before`, the scan it ran until now, left it when it starts
    /// running the other way.
    pub fn turn_scan_line_round(&mut self, before: &crate::TickStrategy) {
        self.tick = crate::interpretation_scan::turned_round_tick(
            GRID_WIDTH,
            GRID_HEIGHT,
            self.tick,
            before,
        );
    }

    /// Whether presses wait for the next step to play them (Note Preview off on a direct layer).
    pub fn has_unplayed_presses(&self) -> bool {
        self.unplayed_before.is_some()
    }

    /// Forgets what the scan bar saw, so its next step compares with dark tiles. Previews stay: a
    /// drain a press takes lands before that press's own notes, so the preview it just sounded
    /// still ends at its finger-up, and the finger-up of one the drain ended releases nothing.
    pub fn forget_scanned_line(&mut self) {
        self.scan_bar = [false; SCAN_BAR_LEN];
    }

    pub fn reset_transport_phase(&mut self) {
        self.tick = 0;
        self.scan_bar = [false; SCAN_BAR_LEN];
        self.previewed.clear();
        self.unplayed_before = None;
        let state = &mut self.state;
        self.random.scope(|| state.reset_transport_phase());
    }

    pub fn set_random_seed(&mut self, seed: RandomSeed) {
        if self.random.random_seed() != Some(seed) {
            self.random = LayerRandom::for_seed(Some(seed));
        }
    }

    pub fn restart_random(&mut self) {
        self.random.restart();
    }

    pub fn interpretation_tick(&self) -> usize {
        self.tick
    }

    pub fn set_interpretation_tick(&mut self, tick: usize) {
        self.tick = tick;
    }

    /// Counts one step without ticking the behavior.
    pub fn advance_interpretation_tick(&mut self) {
        self.tick = self.tick.saturating_add(1);
    }

    pub fn state(&self) -> &NativeBehaviorState {
        &self.state
    }

    pub fn behavior(&self) -> NativeBehavior {
        self.behavior
    }

    pub fn interpretation_profile(&self) -> &InterpretationProfile {
        &self.interpretation_profile
    }

    pub fn mapping_config(&self) -> &MappingConfig {
        &self.mapping_config
    }

    /// True for an overdubbing Looper whose tile presses play instrument `channel`.
    pub fn records_outside_notes_for(&self, channel: u8) -> bool {
        let activate = &self.mapping_config.activate;
        self.state.records_outside_tiles()
            && activate.action == TriggerAction::NoteOn
            && activate.channel.min(15) == channel
    }

    /// The lowest-index tile whose press this layer's mapping plays as `note`.
    pub fn tile_for_note(&self, note: u8) -> Option<usize> {
        activate_tile_for_note(&self.interpretation_profile, &self.mapping_config, note)
    }

    /// Where the transport is inside this layer's step for the inputs that follow.
    pub fn set_step_phase(&mut self, phase: StepPhase) {
        self.step_phase = phase;
    }

    /// Records a press or release of `tile` played elsewhere; false unless overdubbing.
    pub fn record_outside_tile(&mut self, tile: usize, pressed: bool, phase: StepPhase) -> bool {
        self.state.record_outside_tile(tile, pressed, phase)
    }

    fn finalize_events(
        &mut self,
        emitted_events: &[MusicalEvent],
        mapped: Option<&MappingResult>,
    ) -> Result<(Vec<MusicalEvent>, Vec<Option<TileTriggerIntent>>), String> {
        let mapped_event_len = mapped.map(|mapped| mapped.events.len()).unwrap_or(0);
        let mut events = Vec::with_capacity(emitted_events.len() + mapped_event_len);
        events.extend(emitted_events.iter().cloned());
        let mut event_intents = vec![None; emitted_events.len()];
        if let Some(mapped) = mapped {
            events.extend(mapped.events.iter().cloned());
            event_intents.extend(mapped.event_intents.iter().cloned().map(Some));
        }
        let events = apply_global_sound(&events, &self.global_sound);
        if events.len() != event_intents.len() {
            return Err("event intent metadata length mismatch after global sound".into());
        }
        Ok((events, event_intents))
    }
}

/// The longest scan bar: a whole column or row.
const SCAN_BAR_LEN: usize = if GRID_WIDTH > GRID_HEIGHT {
    GRID_WIDTH
} else {
    GRID_HEIGHT
};

fn to_snapshot(model: &BehaviorRenderModel) -> GridSnapshot {
    GridSnapshot {
        width: GRID_WIDTH,
        height: GRID_HEIGHT,
        tiles: model.tiles.clone(),
        trigger_types: model.trigger_types.clone(),
    }
}

mod unplayed_presses;

#[cfg(test)]
mod tests;
