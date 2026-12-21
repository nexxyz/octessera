use super::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum NativeOledMode {
    Normal,
    Splash,
    Off,
}

#[derive(Clone, Debug)]
pub(super) struct NativeUiState {
    pub(super) display_brightness: u8,
    pub(super) grid_brightness: u8,
    pub(super) button_brightness: u8,
    pub(super) master_volume: u8,
    pub(super) ghost_tiles: bool,
    pub(super) aux_auto_hints: bool,
    pub(super) aux_manual_hints: bool,
    pub(super) numeric_display_mode: String,
    pub(super) main_font: String,
    pub(super) small_font: String,
    pub(super) home_visual: String,
    pub(super) perf_view_on_back: bool,
    pub(super) perf_view_at_boot: bool,
    pub(super) screen_sleep_seconds: u16,
    pub(super) dim_timer_seconds: u16,
    pub(super) fn_held: bool,
    pub(super) shift_held: bool,
    pub(super) combined_modifier_held: bool,
    pub(super) fn_button_pressed: bool,
    pub(super) shift_button_pressed: bool,
    pub(super) combined_button_pressed: bool,
    pub(super) layer_select_tile: Option<(usize, usize)>,
    /// The tiles whose press the grid took, until their release.
    pub(super) grid_held: [bool; GRID_WIDTH * GRID_HEIGHT],
    /// Per layer, the held tiles whose press that layer's engine took, so their release reaches
    /// it whichever layer or page takes the finger-up.
    pub(super) grid_taken: [[bool; GRID_WIDTH * GRID_HEIGHT]; LAYER_COUNT],
}

#[derive(Clone)]
pub(super) struct PendingMenuApply {
    pub(super) due_at: Instant,
    pub(super) key: String,
}

#[derive(Clone, Default)]
pub(super) struct NativePendingState {
    pub(super) pending_save_revision: Option<u64>,
    pub(super) pending_default_load_request: Option<(String, Option<u64>)>,
    pub(super) system_persistence: super::system_persistence::SystemPersistenceState,
    pub(super) pending_autosave_payload_due_at: Option<Instant>,
    pub(super) autosave_payload_notified_at: Option<Instant>,
    pub(super) manual_save_request: Option<NativeManualSaveRequest>,
    pub(super) patch_load_after_save: Option<crate::native_menu::PlatformAction>,
    pub(super) system_reset_pending: bool,
    pub(super) native_preset_write: Option<NativePendingPresetWrite>,
    pub(super) pending_aux_turn_toast: Option<PendingNativeToast>,
    pub(super) pending_menu_apply: Option<PendingMenuApply>,
    pub(super) factory_load_due_at: Option<Instant>,
    /// The layer and field of each saved behavior field the load being applied could not read.
    pub(super) lenient_load_fields: Vec<(usize, String)>,
    pub(super) suppress_snapshot_response: bool,
    pub(super) presentation_deferred: bool,
    pub(super) external_autosave_deferred: bool,
    pub(super) tile_hits: Vec<crate::protocol::TileHit>,
    /// A retime's tempo anchor, sent with the next pulse or the next messages.
    pub(super) tempo_anchor: Option<crate::protocol::TempoAnchor>,
    /// Stop cut the sound: the next messages start by silencing the internal audio.
    pub(super) silence_internal_audio: bool,
    /// The MIDI ports move: the next messages start by sending the waiting Gate note-offs.
    pub(super) send_waiting_midi_note_offs: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct NativePendingPresetWrite {
    pub(super) request_id: String,
    pub(super) revision: u64,
    pub(super) request: NativeManualSaveRequest,
    pub(super) catalog: Option<Vec<String>>,
}

#[derive(Clone)]
pub(super) struct NativeDisplayState {
    pub(super) ui: NativeUiState,
    pub(super) hdmi: NativeHdmiConfig,
    pub(super) oled_mode: NativeOledMode,
    pub(super) oled_splash_text: String,
    pub(super) oled_splash_until: Option<Instant>,
    pub(super) startup_splash_presented: bool,
    pub(super) last_interaction_at: Instant,
    pub(super) held_inputs: super::held_inputs::HeldInputs,
    pub(super) aux_mapping_peek_visible: bool,
    pub(super) modifier_hint_started_at: Option<Instant>,
    pub(super) help_popup: Option<NativeHelpPopup>,
    /// Load notices waiting behind the missing-samples popup, shown as it is dismissed.
    pub(super) queued_notices: Vec<NativeHelpPopup>,
    pub(super) audio_overload_notice: super::audio_overload::AudioOverloadNotice,
    pub(super) confirm_dialog: Option<NativeConfirmDialog>,
    pub(super) usb_sd_transfer_modal: Option<NativeUsbSdTransferModal>,
    /// The transfer starts whose answer may still end a preview's mark, kept past their screen
    /// until answered or until a later preview was requested.
    pub(super) usb_sd_transfer_starts: Vec<String>,
    pub(super) system_info_modal: Option<NativeSystemInfoModal>,
    pub(super) hardware_test: Option<NativeHardwareTest>,
    pub(super) setup_portal: Option<NativeSetupPortalState>,
    pub(super) user_data_transfer: Option<NativeUserDataTransferState>,
    /// The transfer question on the last scene the display drew, which Main or Back answers.
    pub(super) drawn_transfer_question: Option<RuntimeUserDataTransferPhase>,
    pub(super) user_data_restore: Option<NativeUserDataRestoreState>,
    pub(super) transients: display_transients::DisplayTransients,
    pub(super) signal: super::signal_view::SignalTapReader,
    pub(super) full_screen_signal: Option<super::signal_view::NativeFullScreenSignal>,
    pub(super) signal_tuning: super::signal_view::VisualTuning,
    /// The home band's and performance view's visual this session; `None` shows none.
    pub(super) session_visual: Option<super::performance_view::ViewVisual>,
    pub(super) performance_view: bool,
    pub(super) aux_view_turn: Option<super::aux_view::AuxViewTurn>,
    /// The Aux visual's bank this session, once a Main turn picked one.
    pub(super) aux_view_bank: Option<super::AuxPriority>,
    pub(super) auto_save_flash_serial: u64,
    pub(super) auto_save_flash_until: Option<Instant>,
    pub(super) toast: Option<NativeToast>,
    pub(super) toast_expires_at: Option<Instant>,
    pub(super) aux_turn_toast_cooldown_until: Option<Instant>,
    /// The visible Aux turn toast's target head and the head it shows, shortened or not, which
    /// stays while repeated turns swap the value.
    pub(super) held_turn_toast: Option<(String, String)>,
    /// The target context the bound pickers were last named in (`aux_target_context`).
    pub(super) bound_pickers_context: Option<u64>,
    pub(super) menu_scroll_offset: usize,
    pub(super) runtime_error_presentation: Option<NativeRuntimeErrorPresentation>,
    /// The background saves whose failure was already on screen. Their retries stay off the
    /// screen until that save works again or the player saves by hand.
    pub(super) shown_save_failures: Vec<crate::RuntimeOperation>,
    pub(super) manual_aux_hints: std::cell::RefCell<Option<super::aux_hints::ManualAuxHintSlots>>,
}

impl NativeDisplayState {
    pub(super) fn new(ui: NativeUiState, now: Instant, hdmi: NativeHdmiConfig) -> Self {
        Self {
            session_visual: super::performance_view::ViewVisual::from_setting(&ui.home_visual),
            performance_view: false,
            aux_view_turn: None,
            aux_view_bank: None,
            ui,
            hdmi,
            oled_mode: NativeOledMode::Splash,
            oled_splash_text: OLED_STARTUP_SPLASH_KEY.into(),
            oled_splash_until: Some(now + Duration::from_millis(OLED_STARTUP_SPLASH_MS)),
            startup_splash_presented: false,
            last_interaction_at: now,
            held_inputs: Default::default(),
            aux_mapping_peek_visible: false,
            modifier_hint_started_at: None,
            help_popup: None,
            queued_notices: Vec::new(),
            audio_overload_notice: Default::default(),
            confirm_dialog: None,
            usb_sd_transfer_modal: None,
            usb_sd_transfer_starts: Vec::new(),
            system_info_modal: None,
            hardware_test: None,
            setup_portal: None,
            user_data_transfer: None,
            drawn_transfer_question: None,
            user_data_restore: None,
            transients: display_transients::DisplayTransients::new(now),
            signal: super::signal_view::SignalTapReader::default(),
            full_screen_signal: None,
            signal_tuning: Default::default(),
            auto_save_flash_serial: 0,
            auto_save_flash_until: None,
            toast: None,
            toast_expires_at: None,
            aux_turn_toast_cooldown_until: None,
            held_turn_toast: None,
            bound_pickers_context: None,
            menu_scroll_offset: 0,
            runtime_error_presentation: None,
            shown_save_failures: Vec::new(),
            manual_aux_hints: std::cell::RefCell::new(None),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct NativeSetupPortalState {
    pub(super) status: RuntimeSetupPortalStatus,
    pub(super) request_id: Option<String>,
    pub(super) revision: Option<u64>,
    pub(super) visible: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct NativeUserDataTransferState {
    pub(super) status: RuntimeUserDataTransferStatus,
    pub(super) request_id: Option<String>,
    pub(super) revision: Option<u64>,
    pub(super) visible: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct NativeRuntimeErrorPresentation {
    pub(super) title: String,
    pub(super) lines: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct NativeTransportState {
    pub(super) transport: RuntimeTransportState,
    pub(super) sync_source: SyncSource,
    pub(super) pending_resync: bool,
    /// After an external MIDI Start, the first clock is the downbeat: it plays the origin steps
    /// without advancing the pulse count.
    pub(super) awaiting_external_downbeat: bool,
    pub(super) bpm: f64,
    pub(super) swing_a: u8,
    pub(super) swing_b: u8,
    pub(super) current_ppqn_pulse: u64,
    pub(super) swung_ppqn_pulse: u64,
    /// The swing the current beat runs on; `swing_a`/`swing_b` take over at the next beat.
    pub(super) applied_swing: super::algorithm::swing::Swing,
    /// The beat the applied swing took over at and the swing before it, which what was placed
    /// before that beat still runs on.
    pub(super) swing_before: (u64, super::algorithm::swing::Swing),
    /// Swung layer steps of the current pulse step that sound after its stamp, by offset.
    pub(super) swung_events: Vec<(u64, RoutedMusicalEvents)>,
    /// Each layer's steps of the current pulse step, kept between pulse steps for their room.
    pub(super) layer_tick_buffers: Vec<super::algorithm::LayerTicks>,
    /// Those ticks put in time order, kept between pulse steps for their room.
    pub(super) tick_order_buffer: Vec<super::algorithm::OrderedTick>,
    pub(super) layer_ticks: Vec<u64>,
    pub(super) layer_algorithm_step_pulses: Vec<u32>,
    pub(super) layer_pulse_accumulators: Vec<u32>,
    /// The step length each accumulator last counted against; 0 until the first pulses after Play.
    pub(super) layer_counted_steps: [u32; LAYER_COUNT],
    /// When the internal clock's last pulse arrived, and the step inside it the short LFOs are at.
    pub(super) lfo_pulse_at: Option<std::time::Instant>,
    pub(super) lfo_sub_pulse: u8,
    pub(super) tempo_lfo: super::modulation::tempo::TempoLfo,
    /// External MIDI channels, one bit each, that sounded a note since the last Stop.
    pub(super) midi_channels_sounded: u16,
    /// While a step's modulation lands: a drain it reaches waits for its layer's next step.
    pub(super) step_modulation: bool,
    /// While a pulse step steps and lands the layers: its pulse is not sent yet.
    pub(super) advancing_layers: bool,
    /// The next pulse played snaps the engine's tempo clock to it: after a rewind and a Continue.
    pub(super) tempo_snap_due: bool,
}

impl NativeTransportState {
    pub(super) fn new(
        bpm: f64,
        (swing_a, swing_b): (u8, u8),
        sync_source: SyncSource,
        algorithm_step_pulses: u32,
    ) -> Self {
        Self {
            transport: RuntimeTransportState::Stopped,
            sync_source,
            pending_resync: false,
            awaiting_external_downbeat: false,
            bpm,
            swing_a,
            swing_b,
            current_ppqn_pulse: 0,
            swung_ppqn_pulse: 0,
            applied_swing: super::algorithm::swing::Swing::new(swing_a, swing_b),
            swing_before: (0, super::algorithm::swing::Swing::new(swing_a, swing_b)),
            swung_events: Vec::new(),
            layer_tick_buffers: vec![Vec::new(); LAYER_COUNT],
            tick_order_buffer: Vec::new(),
            layer_ticks: vec![0; LAYER_COUNT],
            layer_algorithm_step_pulses: vec![algorithm_step_pulses; LAYER_COUNT],
            layer_pulse_accumulators: vec![0; LAYER_COUNT],
            layer_counted_steps: [0; LAYER_COUNT],
            lfo_pulse_at: None,
            lfo_sub_pulse: 0,
            tempo_lfo: Default::default(),
            midi_channels_sounded: 0,
            step_modulation: false,
            advancing_layers: false,
            tempo_snap_due: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct NativeHdmiConfig {
    pub(super) mode: NativeHdmiMode,
    pub(super) show_gridlines: bool,
    pub(super) cycle_measures: u8,
    pub(super) source_layer_index: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct NativeAuxBinding {
    pub(super) turn_key: Option<String>,
    pub(super) press_action: Option<NativeMenuAction>,
}

/// One FX bus slot: its FX type (`none` when empty), that type's params, and the params of the
/// other types it played.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FxSlot {
    pub(crate) fx_type: String,
    pub(crate) params: Value,
    pub(crate) memory: super::type_memory::TypeMemory,
}

impl Default for FxSlot {
    fn default() -> Self {
        Self {
            fx_type: "none".into(),
            params: json!({}),
            memory: Default::default(),
        }
    }
}

/// The FX slots of each bus, `slot1` to `slot3` in its keys.
pub(super) const FX_BUS_SLOT_COUNT: usize = 3;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NativeFxBus {
    pub(crate) name: String,
    pub(crate) slots: [FxSlot; FX_BUS_SLOT_COUNT],
    pub(crate) pan_pos: u8,
    pub(crate) volume_pct: u8,
    pub(crate) auto_name: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct NativeHelpPopup {
    pub(super) title: String,
    pub(super) lines: Vec<String>,
    /// The Aux cap drawn left of each line that has one; empty for a popup without caps.
    pub(super) caps: Vec<Option<crate::oled_frame::OledAuxCap>>,
    pub(super) scroll: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct NativeConfirmDialog {
    pub(super) title: String,
    pub(super) lines: Vec<String>,
    pub(super) options: Vec<String>,
    pub(super) cursor: usize,
    pub(super) action: NativeMenuAction,
    pub(super) cancel_toast: Option<String>,
    pub(super) confirm_before_execute: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct NativeUsbSdTransferModal {
    pub(super) title: String,
    pub(super) lines: Vec<String>,
    /// The request id of the start the screen waits on, once the runtime sent it.
    pub(super) start_request: Option<String>,
}

#[derive(Clone, Debug)]
pub(super) struct NativeToast {
    pub(super) message: String,
    pub(super) shown_at: Instant,
}

#[derive(Clone, Debug)]
pub(super) struct PendingNativeToast {
    pub(super) head: String,
    pub(super) value: String,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct NativeXyTouch {
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) display_x: f32,
    pub(super) display_y: f32,
    pub(super) active: bool,
}

impl Default for NativeXyTouch {
    /// Centered and not pressed.
    fn default() -> Self {
        Self {
            x: 0.5,
            y: 0.5,
            display_x: 0.5,
            display_y: 0.5,
            active: false,
        }
    }
}

/// The Play XY surface: the live touch and glides, and the saved axis bindings and options.
#[derive(Clone, Debug)]
pub(super) struct NativeXyState {
    pub(super) touch: NativeXyTouch,
    pub(super) release: String,
    pub(super) smoothing_ms: u16,
    pub(super) invert_x: bool,
    pub(super) invert_y: bool,
    pub(super) x_glide: Option<NativeXyGlide>,
    pub(super) y_glide: Option<NativeXyGlide>,
    pub(super) x_binding: Option<NativeParamBinding>,
    pub(super) y_binding: Option<NativeParamBinding>,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct NativeXyGlide {
    pub(super) from: f32,
    pub(super) target: f32,
    pub(super) started_at: Instant,
    pub(super) duration: Duration,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct NativePlayFxAssignment {
    pub(super) x: usize,
    pub(super) y: usize,
    pub(super) config: super::play_fx::config::PlayFxConfig,
}

/// A sounding Play FX type: the lit tile and the engine voice it drives, which a same-type sweep
/// takeover keeps from the tile that started it. `edits` are the rows turned since it began
/// sounding; the tile's own stored settings stay as they were.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct NativeActivePlayFx {
    pub(super) tile_id: String,
    pub(super) fx_type: String,
    pub(super) voice_id: String,
    pub(super) edits: std::collections::BTreeMap<String, i64>,
}

impl NativeFxBus {
    /// The 0-based slot of the 1-based slot number in bus keys (`slot2` is `2`).
    pub(super) fn slot_index(number: &str) -> Option<usize> {
        match number {
            "1" => Some(0),
            "2" => Some(1),
            "3" => Some(2),
            _ => None,
        }
    }

    pub(super) fn slot(&self, index: usize) -> Option<(&String, &Value)> {
        let slot = self.slots.get(index)?;
        Some((&slot.fx_type, &slot.params))
    }

    pub(super) fn slot_mut(&mut self, index: usize) -> Option<(&mut String, &mut Value)> {
        let slot = self.slots.get_mut(index)?;
        Some((&mut slot.fx_type, &mut slot.params))
    }
}

impl Default for NativeFxBus {
    fn default() -> Self {
        Self {
            name: "None".into(),
            slots: Default::default(),
            pan_pos: 16,
            volume_pct: 100,
            auto_name: true,
        }
    }
}

impl Default for NativeUiState {
    fn default() -> Self {
        Self {
            display_brightness: 12,
            grid_brightness: 25,
            button_brightness: 35,
            master_volume: 73,
            ghost_tiles: false,
            aux_auto_hints: true,
            aux_manual_hints: true,
            numeric_display_mode: "bar".into(),
            main_font: "octessera".into(),
            small_font: "octessera".into(),
            home_visual: "scope".into(),
            perf_view_on_back: true,
            perf_view_at_boot: false,
            screen_sleep_seconds: 60,
            dim_timer_seconds: 60,
            fn_held: false,
            shift_held: false,
            combined_modifier_held: false,
            fn_button_pressed: false,
            shift_button_pressed: false,
            combined_button_pressed: false,
            layer_select_tile: None,
            grid_held: [false; GRID_WIDTH * GRID_HEIGHT],
            grid_taken: [[false; GRID_WIDTH * GRID_HEIGHT]; LAYER_COUNT],
        }
    }
}
