use super::{AudioManager, AudioSink, OrangeDacStatus};

#[cfg(board_orange)]
impl AudioManager {
    /// Moves the DAC's recovery on; true when it let go of the playing engine, which silences it.
    pub(crate) fn recover_audio_if_due(&mut self) -> bool {
        let mut detached = false;
        if let Some(recovery) = self.orange_dac_recovery.as_mut() {
            let load_rx = &self.load_rx;
            let reset_pending = &mut self.load_status_reset_pending;
            detached = recovery.recover_if_due_with(
                || {
                    if !*reset_pending {
                        if let Some(load_rx) = load_rx.as_ref() {
                            while load_rx.try_recv().is_ok() {}
                        }
                        *reset_pending = true;
                    }
                },
                Some(self.load_tx.clone()),
            );
            if recovery.device_status() == OrangeDacStatus::Healthy {
                self.load_status_reset_pending = false;
            }
        }
        if let Some(recovery) = &self.orange_dac_recovery {
            crate::audio_route::set_status(
                &self.route_registry,
                AudioSink::Jack,
                match recovery.device_status() {
                    OrangeDacStatus::Healthy => crate::audio_route::AudioRouteStatus::Active,
                    OrangeDacStatus::Recovering => crate::audio_route::AudioRouteStatus::Waiting,
                    OrangeDacStatus::Terminal => crate::audio_route::AudioRouteStatus::Faulted,
                },
            );
        }
        detached
    }

    pub(crate) fn report_runtime_terminal_diagnostics(&self) {
        if let Some(recovery) = &self.orange_dac_recovery {
            recovery.report_runtime_terminal();
        }
    }

    pub(crate) fn ensure_selected_routes(&self) -> Result<(), String> {
        if let Some(recovery) = &self.orange_dac_recovery {
            if recovery.runtime_status() == OrangeDacStatus::Terminal {
                return Err("Orange Jack audio stream is not active".into());
            }
        }
        Ok(())
    }
}
