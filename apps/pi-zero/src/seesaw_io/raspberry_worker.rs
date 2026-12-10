use super::{BoardWorker, DesiredLedOutputs, SeesawIo, ShutdownRequest};
use octessera_hal::{NeoKey, NeoTrellis, SeesawInterrupt};

struct RaspberryWorker;

impl BoardWorker for RaspberryWorker {
    fn start(&mut self, _outputs: &mut DesiredLedOutputs) {}

    fn record_scan(&mut self, _succeeded: bool) {}

    fn finish_pass(
        &mut self,
        _shutdown: Option<ShutdownRequest>,
        _outputs: &DesiredLedOutputs,
    ) -> bool {
        false
    }
}

pub(crate) fn spawn_interrupt(
    trellis: NeoTrellis,
    neokey: NeoKey,
    interrupt: SeesawInterrupt,
) -> SeesawIo {
    super::spawn(trellis, neokey, interrupt, RaspberryWorker)
}

impl SeesawIo {
    pub(crate) fn spawn_keyboard(
        &self,
        role: playback_runtime::UsbDataRole,
    ) -> crate::keyboard_capture::KeyboardCapture {
        crate::keyboard_capture::KeyboardCapture::spawn(
            self.input_tx.clone(),
            role == playback_runtime::UsbDataRole::Host,
        )
    }
}
