use realtime_engine::synth::SignalSource;

use crate::native_runner::launch::LaunchAction;

use super::section_labels::{LINK_LABEL, PLAY_LABEL, SHAPE_LABEL, SYSTEM_LABEL};

mod wire;

#[cfg(test)]
mod tests;

/// A menu action the runner performs itself or hands to the host as a platform effect.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlatformAction {
    PresetRefresh,
    PresetSaveAs,
    PresetSaveCurrent,
    PresetRenameApply,
    PresetLoad(String),
    SavedCopiesRefresh,
    SavedCopyLoad(String),
    PresetDelete(String),
    PresetRenamePick(String),
    DefaultSave,
    DefaultLoad,
    SystemSave,
    SystemLoad,
    FactoryLoad,
    SystemClearAll,
    SystemFactoryReset,
    SystemReboot,
    SystemShutdown,
    SystemControlsHelp,
    SystemInfo,
    SystemHardwareTest,
    SystemConfigureWifi,
    SystemBackupRestore,
    SystemUpdateCheck,
    SystemUpdateApply,
    SystemRollback,
    MaintenanceHold,
    MaintenanceRelease,
    UsbSdTransferStart,
    UsbSdTransferStop,
    RecordingStartAudio,
    RecordingStartAudioOled,
    RecordingStop,
    /// The Apply System dialog's save choice.
    RestartSaveChoice,
    /// The dialog shown while a restart save runs.
    RestartSaving,
    /// The Restart? dialog after a restart save.
    RestartApp,
    /// CPU Guard Off, once its dialog is confirmed.
    CpuGuardOff,
    MidiPanic,
    /// `None` disconnects the port.
    MidiOutput(Option<String>),
    MidiInput(Option<String>),
    /// Desktop only; `None` is the system default output.
    AudioOutput(Option<String>),
    MidiCcLearn(usize),
    BluetoothScan,
    BluetoothToggle(String),
    BluetoothPair(String),
    BluetoothForget(String),
    PlayFxMap,
    FaderTileMap,
    TriggerProbabilityAssign(usize),
    DelayStampAssign(usize),
    NoteStampAssign(usize),
    ArpPatternAssign(usize),
    /// An action of the Launch page on one layer.
    Launch(LaunchAction, usize),
    Signal(SignalSource),
    SampleAssign {
        instrument_slot: usize,
        sample_slot: usize,
    },
    SampleOpen {
        instrument_slot: usize,
        sample_slot: usize,
        dir: String,
    },
    SampleEnter {
        instrument_slot: usize,
        sample_slot: usize,
        dir: String,
    },
    SampleUp {
        instrument_slot: usize,
        sample_slot: usize,
    },
    SamplePick {
        instrument_slot: usize,
        sample_slot: usize,
        path: String,
    },
    SampleFavoriteSet {
        instrument_slot: usize,
        sample_slot: usize,
    },
    SampleFavoriteRemove {
        instrument_slot: usize,
        sample_slot: usize,
    },
    DrumAssign {
        slot: usize,
        voice: usize,
    },
    DrumPreview {
        slot: usize,
        voice: usize,
    },
    MidiDrumAssign(usize),
    FactoryInstrumentLoad {
        kind: FactoryLoadKind,
        slot: usize,
        id: String,
    },
}

/// The factory preset or kit families an instrument slot can load.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FactoryLoadKind {
    SynthPreset,
    FmPreset,
    PluckPreset,
    SampleKit,
    DrumKit,
}

impl FactoryLoadKind {
    /// The instrument type a load of this family makes the slot, as the menu names it.
    pub fn type_label(self) -> &'static str {
        match self {
            Self::SynthPreset => "Synth",
            Self::FmPreset => "FM",
            Self::PluckPreset => "Plucked",
            Self::SampleKit => "Sampler",
            Self::DrumKit => "Drum",
        }
    }
}

impl PlatformAction {
    /// The menu section that owns the action, so a hint for it takes that section's colour.
    pub(crate) fn home_section(&self) -> &'static str {
        match self {
            Self::MidiCcLearn(_)
            | Self::TriggerProbabilityAssign(_)
            | Self::DelayStampAssign(_)
            | Self::NoteStampAssign(_)
            | Self::ArpPatternAssign(_) => LINK_LABEL,
            Self::PlayFxMap
            | Self::FaderTileMap
            | Self::Launch(..)
            | Self::RecordingStartAudio
            | Self::RecordingStartAudioOled
            | Self::RecordingStop => PLAY_LABEL,
            Self::Signal(_)
            | Self::SampleAssign { .. }
            | Self::SampleOpen { .. }
            | Self::SampleEnter { .. }
            | Self::SampleUp { .. }
            | Self::SamplePick { .. }
            | Self::SampleFavoriteSet { .. }
            | Self::SampleFavoriteRemove { .. }
            | Self::DrumAssign { .. }
            | Self::DrumPreview { .. }
            | Self::MidiDrumAssign(_)
            | Self::FactoryInstrumentLoad { .. } => SHAPE_LABEL,
            Self::PresetRefresh
            | Self::PresetSaveAs
            | Self::PresetSaveCurrent
            | Self::PresetRenameApply
            | Self::PresetLoad(_)
            | Self::SavedCopiesRefresh
            | Self::SavedCopyLoad(_)
            | Self::PresetDelete(_)
            | Self::PresetRenamePick(_)
            | Self::DefaultSave
            | Self::DefaultLoad
            | Self::SystemSave
            | Self::SystemLoad
            | Self::FactoryLoad
            | Self::SystemClearAll
            | Self::SystemFactoryReset
            | Self::SystemReboot
            | Self::SystemShutdown
            | Self::SystemControlsHelp
            | Self::SystemInfo
            | Self::SystemHardwareTest
            | Self::SystemConfigureWifi
            | Self::SystemBackupRestore
            | Self::SystemUpdateCheck
            | Self::SystemUpdateApply
            | Self::SystemRollback
            | Self::MaintenanceHold
            | Self::MaintenanceRelease
            | Self::UsbSdTransferStart
            | Self::UsbSdTransferStop
            | Self::RestartSaveChoice
            | Self::RestartSaving
            | Self::RestartApp
            | Self::CpuGuardOff
            | Self::MidiPanic
            | Self::MidiOutput(_)
            | Self::MidiInput(_)
            | Self::AudioOutput(_)
            | Self::BluetoothScan
            | Self::BluetoothToggle(_)
            | Self::BluetoothPair(_)
            | Self::BluetoothForget(_) => SYSTEM_LABEL,
        }
    }

    /// The name a click picker and a bound click's toast give an action whose menu row only
    /// says `Preview`, `Learn` or `Assign`: `I1 V3 Preview`, `CC2 Learn`, `L4 Prob. Assign`.
    pub(crate) fn mapping_label(&self) -> Option<String> {
        Some(match self {
            Self::DrumPreview { slot, voice } => format!("I{} V{} Preview", slot + 1, voice + 1),
            Self::DrumAssign { slot, voice } => format!("I{} V{} Assign", slot + 1, voice + 1),
            Self::MidiDrumAssign(slot) => format!("I{} MIDI Assign", slot + 1),
            Self::NoteStampAssign(layer) => format!("L{} Note Assign", layer + 1),
            Self::MidiCcLearn(slot) => format!("CC{} Learn", slot + 1),
            Self::TriggerProbabilityAssign(layer) => format!("L{} Prob. Assign", layer + 1),
            Self::DelayStampAssign(layer) => format!("L{} Delay Assign", layer + 1),
            Self::ArpPatternAssign(layer) => format!("L{} Arp Assign", layer + 1),
            Self::Launch(action, layer) => format!("L{} {}", layer + 1, action.label()),
            _ => return None,
        })
    }

    /// Whether the action writes the patch or a preset, which waits while autosave is deferred.
    pub(crate) fn is_manual_save(&self) -> bool {
        matches!(
            self,
            Self::DefaultSave
                | Self::PresetSaveAs
                | Self::PresetRenameApply
                | Self::PresetSaveCurrent
        )
    }
}
