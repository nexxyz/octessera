use super::*;

impl UserDataTransferService {
    pub(crate) fn confirm_pending_restore(&self, approved: bool) -> bool {
        let mut hold = None;
        let pending = {
            let Ok(mut state) = self.inner.state.lock() else {
                return false;
            };
            if state.session.is_none() || self.inner.stop.load(Ordering::Acquire) {
                return false;
            }
            let pending = match std::mem::replace(&mut state.restore, RestoreState::None) {
                RestoreState::Pending(pending) => *pending,
                other => {
                    state.restore = other;
                    return false;
                }
            };
            super::queue_transfer_status(&mut state);
            if !approved {
                state.restore = RestoreState::Finished {
                    session: pending.session.clone(),
                    outcome: RestoreOutcome::Cancelled,
                };
            } else {
                self.inner.store_write_barrier.invalidate();
                hold = Some(PlaybackHold::new(&self.inner.playback_hold));
                super::export_gate::request_transport_stop(
                    &self.inner,
                    super::export_gate::TransportStop::Always,
                );
                state.restore = RestoreState::Restoring {
                    session: pending.session.clone(),
                };
                super::queue_runtime_status(
                    &mut state,
                    RuntimeStoreResult::UserDataRestoreStatus {
                        status: RuntimeUserDataRestoreStatus {
                            phase: RuntimeUserDataRestorePhase::Restoring,
                        },
                    },
                );
            }
            pending
        };
        if !approved {
            remove_stage(&pending.staged);
            return true;
        }
        let session = pending.session.clone();
        let worker_session = session.clone();
        let stage_root = pending.staged.root.clone();
        let worker_stage_root = stage_root.clone();
        let inner = self.inner.clone();
        let Ok(mut worker_slot) = self.inner.restore_worker.lock() else {
            fail_restore_start(&self.inner, &stage_root, session);
            return true;
        };
        let worker = thread::Builder::new()
            .name("octessera-user-data-restore".into())
            .spawn(move || {
                let archive_was_there =
                    pre_restore_archive_exists(&inner.store_dir, &worker_session);
                let result = (|| {
                    if !super::export_gate::wait_for_transport_stop(&inner) {
                        return Err("playback did not stop".to_string());
                    }
                    drop(
                        inner
                            .store_lock
                            .lock()
                            .map_err(|_| "pi store is unavailable".to_string())?,
                    );
                    let preflight = inner
                        .restore_preflight
                        .lock()
                        .map_err(|_| "restore preflight is unavailable".to_string())?
                        .clone();
                    if let Some(preflight) = preflight {
                        preflight()?;
                    }
                    crate::user_data_restore::restore(
                        &crate::user_data_restore::LiveFilesystems,
                        &inner.store_lock,
                        crate::user_data_restore::UserDataDirs {
                            store: &inner.store_dir,
                            samples: &inner.samples_dir,
                            recordings: &inner.recordings_dir,
                            screen_recordings: &inner.screen_recordings_dir,
                        },
                        &worker_session,
                        pending.staged,
                    )
                })();
                drop(hold);
                if let Err(error) = &result {
                    eprintln!("restore failed: {error}");
                }
                inner.store_write_barrier.finish(result.is_ok());
                remove_stage_root(&worker_stage_root);
                let pre_restore_kept = !archive_was_there
                    && pre_restore_archive_exists(&inner.store_dir, &worker_session);
                let phase = restore_finished_phase(&result, pre_restore_kept);
                if let Ok(mut state) = inner.state.lock() {
                    state.restore = RestoreState::Finished {
                        session: worker_session,
                        outcome: restore_outcome(&result),
                    };
                    super::queue_runtime_status(
                        &mut state,
                        RuntimeStoreResult::UserDataRestoreStatus {
                            status: RuntimeUserDataRestoreStatus { phase },
                        },
                    );
                }
            })
            .map_err(|_| "restore worker failed to start".to_string());
        match worker {
            Ok(join) => *worker_slot = Some(join),
            Err(_) => fail_restore_start(&self.inner, &stage_root, session),
        }
        true
    }
}

fn fail_restore_start(inner: &Arc<TransferInner>, stage_root: &Path, session: String) {
    remove_stage_root(stage_root);
    inner.store_write_barrier.finish(false);
    if let Ok(mut state) = inner.state.lock() {
        state.restore = RestoreState::Finished {
            session,
            outcome: RestoreOutcome::Failed,
        };
        super::queue_runtime_status(
            &mut state,
            RuntimeStoreResult::UserDataRestoreStatus {
                status: RuntimeUserDataRestoreStatus {
                    phase: RuntimeUserDataRestorePhase::FailedUnchanged,
                },
            },
        );
    }
}

fn restore_finished_phase(
    result: &Result<(), String>,
    pre_restore_kept: bool,
) -> RuntimeUserDataRestorePhase {
    match result {
        Ok(()) => RuntimeUserDataRestorePhase::Succeeded,
        Err(error) if error == crate::user_data_restore::EARLIER_RESTORE_UNFINISHED => {
            RuntimeUserDataRestorePhase::EarlierRestoreUnfinished
        }
        Err(_) if pre_restore_kept => RuntimeUserDataRestorePhase::Failed,
        Err(_) => RuntimeUserDataRestorePhase::FailedUnchanged,
    }
}

/// Whether this session's pre-restore archive is on the card; a failed restore that put the live
/// data back removes the one it wrote.
fn pre_restore_archive_exists(store_dir: &Path, session: &str) -> bool {
    store_dir.parent().is_some_and(|parent| {
        let staging = parent.join(crate::user_data_restore::STAGING_DIR_NAME);
        crate::user_data_restore::pre_restore_backup_path(&staging, session).exists()
    })
}

fn restore_outcome(result: &Result<(), String>) -> RestoreOutcome {
    if result.is_ok() {
        RestoreOutcome::Restored
    } else if result
        .as_ref()
        .err()
        .is_some_and(|error| error.contains("audio recording is active"))
    {
        RestoreOutcome::BlockedRecordingActive
    } else if result
        .as_ref()
        .err()
        .is_some_and(|error| error == crate::user_data_restore::EARLIER_RESTORE_UNFINISHED)
    {
        RestoreOutcome::BlockedEarlierRestore
    } else {
        RestoreOutcome::Failed
    }
}
