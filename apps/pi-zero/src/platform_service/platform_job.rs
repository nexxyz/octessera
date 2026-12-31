use playback_runtime::RuntimePlatformRequest;
#[cfg(test)]
use std::sync::mpsc::{Receiver, SyncSender};

pub struct PlatformJob {
    pub request: RuntimePlatformRequest,
    pub kind: PlatformJobKind,
    pub(super) store_write_generation: Option<u64>,
}

pub enum PlatformJobKind {
    ListPresets,
    DeletePreset {
        name: String,
    },
    SaveSystem {
        payload: serde_json::Value,
    },
    ApplyDeviceConfig {
        payload: serde_json::Value,
        usb_change: Option<crate::device_apply::UsbChange>,
    },
    ListSamples {
        instrument_slot: usize,
        sample_slot: usize,
        dir: String,
    },
    UsbSdTransferStart,
    UsbSdTransferStop,
    UpdateCheck,
    UpdateApply,
    Rollback,
    SystemInfo,
    QueueBarrier {
        completed: crate::runtime_handoff::Sender<()>,
    },
    #[cfg(test)]
    #[cfg_attr(all(test, board_orange), allow(dead_code))]
    TestGate {
        entered: SyncSender<()>,
        release: Receiver<()>,
    },
}

impl PlatformJob {
    pub fn new(request: RuntimePlatformRequest, kind: PlatformJobKind) -> Self {
        Self {
            request,
            kind,
            store_write_generation: None,
        }
    }
}

impl PlatformJobKind {
    pub(super) fn is_store_write(&self) -> bool {
        matches!(
            self,
            Self::DeletePreset { .. } | Self::SaveSystem { .. } | Self::ApplyDeviceConfig { .. }
        )
    }
}
