use super::super::grid_assign::GridAssign;
use super::super::snapshot::display_active_tiles;
use super::super::toast::text::scrolled_toast;
use super::super::{
    display_transients::DisplayTransientPresentation, GridInteraction, NativeFxBus,
    NativeInstrumentSlot, NativeOledMode, NativeRunner, NativeTransportState, NativeUiState, Value,
    GRID_HEIGHT, GRID_WIDTH,
};
use super::leds::base_led_snapshot;
use crate::native_menu::NativeMenuBarValue;
use crate::native_runner::display_animations::AnimationFrame;
use crate::native_runner::snapshot::display::{DisplayScrollMetadata, DisplaySnapshot};
use crate::native_runner::AuxPriority;
use crate::oled_frame::{
    OledAnimationInput, OledAuxHints, OledAuxView, OledBarInput, OledBarStyle, OledDisplayInput,
    OledFont, OledPresentationInput, OledPresentationMetrics, OledRuntimeErrorMetadata,
    OledSaveFlash, OledScrollInput, OledSignalView, OledSplash, OledTransportFlash,
    OledTransportIcon, OledTransportInput,
};
use crate::protocol::{MidiPort, RuntimeUserDataTransferPhase};
use platform_core::BehaviorRenderModel;

mod conversion;
mod hardware;
pub use hardware::{
    NativeControlButtonPresentation, NativeGridPresentation, NativeHardwarePresentation,
    NativeHdmiMode, NativeHdmiPresentation, NativeLedPresentation,
};
#[cfg(test)]
mod hardware_tests;

struct AudioScene {
    instruments: Vec<NativeInstrumentSlot>,
    buses: Vec<NativeFxBus>,
    slots: Vec<String>,
    params: Vec<Value>,
}

enum HdmiGrid {
    Black,
    Live,
    Model(BehaviorRenderModel),
}

struct HdmiScene {
    mode: NativeHdmiMode,
    show_gridlines: bool,
    cycle_measures: u8,
    source_layer_index: usize,
    source_behavior_id: String,
    grid: HdmiGrid,
}

pub struct PresentationScene {
    generation: u64,
    display: DisplaySnapshot,
    title_color: u16,
    behavior_id: String,
    toast: String,
    off: bool,
    splash: String,
    editing: bool,
    led_rgb: Vec<u8>,
    active_tiles: Vec<bool>,
    hdmi: HdmiScene,
    transport: NativeTransportState,
    tick: u64,
    play_mode: super::super::PlayMode,
    active_play_mode: super::super::ActivePlayMode,
    momentary_grid: bool,
    ui: NativeUiState,
    voice_stealing_mode: realtime_engine::synth::VoiceStealingMode,
    leds_dimmed: bool,
    aux_auto_map_enabled: bool,
    aux_priority: AuxPriority,
    audio_config_revision: u64,
    save_flash: OledSaveFlash,
    auto_save_flash_serial: u64,
    change_queued: bool,
    cpu_warn_percent: u8,
    midi_enabled: bool,
    selected_midi_output_id: Option<String>,
    selected_midi_input_id: Option<String>,
    midi_outputs: Vec<MidiPort>,
    midi_inputs: Vec<MidiPort>,
    midi_status: Option<String>,
    midi_clock_out_enabled: bool,
    midi_respond_to_start_stop: bool,
    neo_key_colors: [[u8; 3]; 4],
    transient: DisplayTransientPresentation,
    aux_hints: OledAuxHints,
    animation: OledAnimationInput,
    signal: Option<OledSignalView>,
    title_right: String,
    aux_view: Option<OledAuxView>,
    audio: Option<AudioScene>,
    transfer_question: Option<RuntimeUserDataTransferPhase>,
}

impl NativeRunner {
    pub(in crate::native_runner) fn capture_presentation_scene(
        &self,
        include_audio_config: bool,
    ) -> Result<PresentationScene, String> {
        #[cfg(any(test, feature = "test-support"))]
        if self.test_snapshot_failure.replace(false) {
            return Err("test snapshot construction failure".into());
        }
        let now = self.display.transients.now();
        let transient = self.display.transients.presentation(now);
        let model = self.active_engine().seen_model();
        let active_tiles = display_active_tiles(&model.tiles);
        let mut leds = base_led_snapshot(&model);
        self.apply_ghost_tiles(&mut leds, &model);
        self.apply_scan_progress_overlay(&mut leds);
        self.apply_play_overlay(&mut leds, transient);
        match self.grid_assign {
            Some(GridAssign::Sample { slot }) => {
                let sample_slot = self.assigned_sample_slot(slot);
                self.apply_sample_assignment_overlay(slot, sample_slot, &mut leds);
            }
            Some(GridAssign::Drum { slot }) => {
                let voice = self.assigned_drum_voice(slot);
                self.apply_drum_assignment_overlay(slot, voice, &mut leds);
            }
            Some(GridAssign::MidiDrum { slot }) => {
                self.apply_midi_drum_assignment_overlay(slot, &mut leds);
            }
            Some(GridAssign::TriggerProbability(layer)) => {
                self.apply_trigger_probability_overlay(layer, &mut leds);
            }
            Some(GridAssign::DelayStamp(layer)) => {
                self.apply_delay_stamp_overlay(layer, &mut leds);
            }
            Some(GridAssign::NoteStamp(layer)) => {
                self.apply_note_stamp_overlay(layer, &mut leds);
            }
            Some(GridAssign::ArpPattern(layer)) => {
                self.apply_arp_pattern_overlay(layer, &mut leds);
            }
            _ => {}
        }
        self.apply_param_mod_overlay(&mut leds);
        self.apply_fn_overlay(&mut leds);
        if let Some(test) = &self.display.hardware_test {
            test.paint_grid(&mut leds);
        }
        let mut led_rgb = Vec::with_capacity(GRID_WIDTH * GRID_HEIGHT * 3);
        for led in leds {
            led.append_rgb(&mut led_rgb);
        }
        let hdmi_mode = self.display.hdmi.mode;
        let source_layer_index = self.hdmi_source_layer_index(hdmi_mode);
        let source_behavior_id = self
            .layers
            .get(source_layer_index)
            .map(|layer| layer.behavior_id.clone())
            .unwrap_or_else(|| "none".into());
        let grid = match hdmi_mode {
            NativeHdmiMode::LiveGrid => HdmiGrid::Live,
            NativeHdmiMode::PlainGrid => HdmiGrid::Model(model),
            NativeHdmiMode::ActiveBehavior | NativeHdmiMode::CycleBehaviors
                if source_layer_index == self.active_layer_index
                    && source_behavior_id != "none" =>
            {
                HdmiGrid::Model(model)
            }
            NativeHdmiMode::ActiveBehavior | NativeHdmiMode::CycleBehaviors => self
                .hdmi_model_for_layer(source_layer_index)
                .map(HdmiGrid::Model)
                .unwrap_or(HdmiGrid::Black),
            NativeHdmiMode::Terminal => HdmiGrid::Black,
        };
        let menu = self.menu.snapshot();
        let title_color = menu.section_color;
        let display = self.display_snapshot(menu);
        let toast = self
            .display
            .toast
            .as_ref()
            .map(|toast| scrolled_toast(toast, now, self.toast_holds_at_end()))
            .unwrap_or_default();
        let off = self.display.oled_mode == NativeOledMode::Off;
        let splash = if self.display.runtime_error_presentation.is_none()
            && self.display.oled_mode == NativeOledMode::Splash
        {
            self.display.oled_splash_text.clone()
        } else {
            String::new()
        };
        let editing = self.menu.state.editing && self.display.help_popup.is_none();
        let menu_frame = !off && splash.is_empty();
        let signal = self.signal_presentation(&display, menu_frame, now);
        let animation = self.display.transients.observe_animations(
            &AnimationFrame {
                display: &display,
                title_color,
                editing,
                fonts: [
                    OledFont::from_setting(&self.display.ui.main_font),
                    OledFont::from_setting(&self.display.ui.small_font),
                ],
                toast: &toast,
                menu_stack: self
                    .is_canonical_menu_presentation()
                    .then_some(self.menu.state.stack.as_slice()),
                menu_frame,
                signal: signal.as_ref(),
            },
            now,
        );
        let audio = include_audio_config.then(|| AudioScene {
            instruments: self.instruments.clone(),
            buses: self.fx_buses.clone(),
            slots: self.global_fx_slots.clone(),
            params: self.global_fx_params.clone(),
        });
        Ok(PresentationScene {
            generation: self.display.transients.generation(),
            display,
            title_color,
            behavior_id: self.active_behavior().id().to_string(),
            toast,
            off,
            splash,
            editing,
            led_rgb,
            active_tiles,
            hdmi: HdmiScene {
                mode: self.display.hdmi.mode,
                show_gridlines: self.display.hdmi.show_gridlines,
                cycle_measures: self.display.hdmi.cycle_measures,
                source_layer_index,
                source_behavior_id,
                grid,
            },
            transport: self.transport.clone(),
            tick: self
                .transport
                .layer_ticks
                .get(self.active_layer_index)
                .copied()
                .unwrap_or(0),
            play_mode: self.play_mode,
            active_play_mode: self.active_play_mode,
            momentary_grid: self
                .active_behavior()
                .grid_interaction()
                .unwrap_or(GridInteraction::Paint)
                == GridInteraction::Momentary,
            ui: self.display.ui.clone(),
            voice_stealing_mode: self.voice_stealing_mode,
            leds_dimmed: self.leds_dimmed(),
            aux_auto_map_enabled: self.aux_auto_map_enabled,
            aux_priority: self.aux_priority,
            audio_config_revision: self.audio_revisions.revision,
            save_flash: if !self.display.shown_save_failures.is_empty() {
                OledSaveFlash::Failing
            } else if self.auto_save_flash_active() {
                OledSaveFlash::Flash
            } else {
                OledSaveFlash::None
            },
            auto_save_flash_serial: self.display.auto_save_flash_serial,
            change_queued: self.change_is_queued(),
            cpu_warn_percent: self.dsp_config.worker_warning_threshold.percent(),
            midi_enabled: self.midi.enabled,
            selected_midi_output_id: self.midi.output_id.clone(),
            selected_midi_input_id: self.midi.input_id.clone(),
            midi_outputs: self.midi_outputs.clone(),
            midi_inputs: self.midi_inputs.clone(),
            midi_status: self.midi_status.clone(),
            midi_clock_out_enabled: self.midi.clock_out_enabled,
            midi_respond_to_start_stop: self.midi.respond_to_start_stop,
            neo_key_colors: self.neo_key_colors(transient),
            transient,
            aux_hints: self.aux_hints(),
            animation,
            signal,
            title_right: self.performance_view_tempo(),
            aux_view: self.aux_view_presentation(menu_frame, now),
            audio,
            transfer_question: self
                .transfer_confirmation()
                .filter(|_| menu_frame)
                .map(|transfer| transfer.status.phase.clone()),
        })
    }
}

impl PresentationScene {
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// The transfer question this scene shows, which a Main or Back press answers once it is
    /// drawn; none on a dark or splash OLED.
    pub fn transfer_question(&self) -> Option<&RuntimeUserDataTransferPhase> {
        self.transfer_question.as_ref()
    }

    /// The recording pulse only moves while the menu shows, so a dark or splash OLED
    /// is not redrawn for it.
    pub(super) fn recording_pulse_dim(&self) -> bool {
        self.transient.recording_pulse_dim && !self.off && self.splash.is_empty()
    }

    pub fn oled_presentation_input(
        &self,
        metrics: OledPresentationMetrics,
        runtime_error: Option<OledRuntimeErrorMetadata>,
    ) -> OledPresentationInput {
        let display = &self.display;
        OledPresentationInput {
            display: OledDisplayInput {
                off: self.off,
                splash: match self.splash.as_str() {
                    "" => OledSplash::None,
                    "sleep" => OledSplash::Sleep,
                    "shutdown" => OledSplash::Shutdown,
                    _ => OledSplash::Boot,
                },
                toast: self.toast.clone(),
                signal: self.signal.clone(),
                title_right: self.title_right.clone(),
                aux_view: self.aux_view.clone(),
                ..oled_body_input(
                    display,
                    self.title_color,
                    self.editing,
                    [
                        OledFont::from_setting(&self.ui.main_font),
                        OledFont::from_setting(&self.ui.small_font),
                    ],
                )
            },
            selected_row: display.selected_row,
            transport: OledTransportInput {
                icon: match self.transport.transport {
                    super::super::RuntimeTransportState::Playing => OledTransportIcon::Play,
                    super::super::RuntimeTransportState::Paused => OledTransportIcon::Pause,
                    super::super::RuntimeTransportState::Stopped => OledTransportIcon::Stop,
                },
                flash: match self.transient.transport_flash {
                    super::super::TransportFlash::None => OledTransportFlash::None,
                    super::super::TransportFlash::Beat => OledTransportFlash::Beat,
                    super::super::TransportFlash::Measure => OledTransportFlash::Measure,
                },
            },
            event_dot_level: self.transient.event_dot_level,
            change_queued: self.change_queued,
            display_brightness: self.ui.display_brightness,
            cpu_warn_percent: self.cpu_warn_percent,
            save_flash: self.save_flash.clone(),
            save_flash_serial: self.auto_save_flash_serial,
            aux_hints: self.aux_hints.clone(),
            aux_shift_layer: self.ui.shift_held || self.ui.combined_modifier_held,
            recording_active: self.transient.recording_active,
            recording_pulse_dim: self.recording_pulse_dim(),
            metrics,
            runtime_error,
            animation: self.animation.clone(),
        }
    }
}

/// The body parts of a display as the OLED renderer takes them.
pub(in crate::native_runner) fn oled_body_input(
    display: &DisplaySnapshot,
    title_color: u16,
    editing: bool,
    [main_font, small_font]: [OledFont; 2],
) -> OledDisplayInput {
    OledDisplayInput {
        body_layout: display.body_layout,
        title: display.title.clone(),
        title_color,
        lines: display.lines.clone(),
        colors: display.colors.clone(),
        bars: display
            .bar_values
            .iter()
            .map(|bar| bar.as_ref().map(oled_bar_input))
            .collect(),
        rows: display.rows.clone(),
        scroll: display.scroll.as_ref().map(oled_scroll_input),
        editing,
        main_font,
        small_font,
        ..OledDisplayInput::default()
    }
}

pub(in crate::native_runner) fn oled_bar_input(bar: &NativeMenuBarValue) -> OledBarInput {
    OledBarInput {
        fraction: f32::from(bar.frac_pct) / 100.0,
        style: if bar.style.as_deref() == Some("marker") {
            OledBarStyle::Marker
        } else {
            OledBarStyle::Fill
        },
    }
}

pub(in crate::native_runner) fn oled_scroll_input(
    scroll: &DisplayScrollMetadata,
) -> OledScrollInput {
    OledScrollInput {
        offset: scroll.scroll_offset,
        total_rows: scroll.total_rows,
        visible_rows: scroll.visible_rows,
    }
}
