use crate::audio_thread::OutputReport;
use crate::host_adapter::DesktopPlaybackHostAdapter;
use crate::types::{encode_runtime_responses, RUNTIME_MESSAGES_EVENT, RUNTIME_UI_REFRESH_MS};
use playback_runtime::{
    HostAdapter, HostMessage, NativeRunner, PlaybackRuntime, RunnerMessage, RuntimeAdapterError,
    RuntimeIngest, RuntimePresentationMetrics, RuntimeTransportState, SyncSource,
};
use rodio_engine_source::LateTimedEventLog;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

mod commands;
mod config;
mod emit;
#[cfg(debug_assertions)]
mod perf;
mod platform_service;
mod queue;
mod requests;
mod shutdown;

#[cfg(test)]
mod tests;

pub(crate) use config::{desktop_native_runner_config, DESKTOP_AUTO_START_LOADS};
pub(crate) use emit::RuntimeEmitter;
#[cfg(debug_assertions)]
use perf::RuntimePerfCounters;
use queue::{run_command_batch, BatchStep};
pub(crate) use requests::{
    request_worker_dispatch, request_worker_exit_preparation, DISPATCH_REPLY_TIMEOUT,
    EXIT_PREPARATION_TIMEOUT,
};

const PLAYING_SNAPSHOT_INTERVAL_MS: u64 = 50;
const XY_GLIDE_TICK: Duration = Duration::from_millis(8);
/// Sequenced output lead on the desktop. The worker's 1 ms wait can last a full Windows timer
/// tick (about 15.6 ms), and WASAPI renders in 10 ms bursts, so events need more lead than on
/// the boards to reach the engine before their frame is rendered.
const DESKTOP_SEQUENCED_OUTPUT_DELAY: Duration = Duration::from_millis(30);

pub(crate) enum WorkerCommand {
    Dispatch(HostMessage, Sender<Result<(), String>>),
    NativeMidiRealtime(Vec<u8>, Instant),
    NativeMidiControlChange(playback_runtime::MidiControlChange),
    NativeMidiNote(playback_runtime::MidiNote),
    /// The picked Notes In port's device was unplugged or plugged back in.
    MidiInputReconnected(String, Result<bool, String>),
    /// The MIDI outputs listed now, after the list changed.
    MidiOutputsListed(Vec<String>),
    PresentationMetrics(RuntimePresentationMetrics),
    PrepareExit(Sender<()>),
}

pub(crate) struct RuntimeWorker {
    emitter: Arc<dyn RuntimeEmitter>,
    audio_failure_rx: Receiver<RuntimeAdapterError>,
    output_report_rx: Receiver<OutputReport>,
    audio_prep_result_rx: Receiver<HostMessage>,
    playback: PlaybackRuntime,
    runner: NativeRunner,
    adapter: DesktopPlaybackHostAdapter,
    platform_service_result_rx: Receiver<Vec<HostMessage>>,
    /// The app is about to close: the worker only waits for the exit, so nothing plays on under
    /// the last picture.
    closing: bool,
    last_advance_at: Instant,
    last_xy_glide_tick_at: Instant,
    last_ui_refresh_at: Instant,
    last_snapshot_cadence_at: Instant,
    last_observed_snapshot_revision: u64,
    late_timed_events: LateTimedEventLog,
    #[cfg(debug_assertions)]
    perf: RuntimePerfCounters,
}

impl RuntimeWorker {
    fn new(
        emitter: Arc<dyn RuntimeEmitter>,
        audio_failure_rx: Receiver<RuntimeAdapterError>,
        output_report_rx: Receiver<OutputReport>,
        audio_prep_result_rx: Receiver<HostMessage>,
        adapter: DesktopPlaybackHostAdapter,
        platform_service_result_rx: Receiver<Vec<HostMessage>>,
    ) -> Self {
        Self {
            emitter,
            audio_failure_rx,
            output_report_rx,
            audio_prep_result_rx,
            playback: desktop_playback_runtime(),
            runner: NativeRunner::new_with_unbuilt_menu(desktop_native_runner_config())
                .expect("native runner should initialize"),
            adapter,
            platform_service_result_rx,
            closing: false,
            last_advance_at: Instant::now(),
            last_xy_glide_tick_at: Instant::now(),
            last_ui_refresh_at: Instant::now(),
            last_snapshot_cadence_at: Instant::now(),
            last_observed_snapshot_revision: 0,
            late_timed_events: LateTimedEventLog::new(Instant::now(), "[runtime-perf] "),
            #[cfg(debug_assertions)]
            perf: RuntimePerfCounters::new(),
        }
    }

    pub(crate) fn spawn(
        emitter: Arc<dyn RuntimeEmitter>,
        audio_failure_rx: Receiver<RuntimeAdapterError>,
        output_report_rx: Receiver<OutputReport>,
        audio_prep_result_rx: Receiver<HostMessage>,
        adapter: DesktopPlaybackHostAdapter,
        platform_service_result_rx: Receiver<Vec<HostMessage>>,
    ) -> Sender<WorkerCommand> {
        let (tx, rx) = mpsc::channel::<WorkerCommand>();
        thread::spawn(move || {
            let mut worker = RuntimeWorker::new(
                emitter,
                audio_failure_rx,
                output_report_rx,
                audio_prep_result_rx,
                adapter,
                platform_service_result_rx,
            );
            worker.run(rx);
        });
        tx
    }

    fn run(&mut self, rx: Receiver<WorkerCommand>) {
        if let Err(err) = self.initialize_host_state() {
            self.handle_error(err);
        }
        while !self.closing {
            if let Err(err) = self.maybe_advance() {
                self.handle_error(err);
            }
            self.handle_ready_commands(&rx);
            if self.closing {
                break;
            }
            if let Err(err) = self.flush_deferred_host_work() {
                self.handle_error(err);
            }
            self.poll_platform_service_results();
            self.poll_audio_prep_results();
            self.poll_audio_failures();
            self.late_timed_events.log_increase(Instant::now());
            if let Err(err) = self.maybe_refresh_ui() {
                self.handle_error(err);
            }
            let wait = if self.is_internal_playing() {
                Duration::from_millis(1)
            } else {
                // An Arp turn or a One-Shot MIDI end due while the transport rests wakes the
                // worker on time.
                let arp_due = self.runner.next_arp_deadline().map(|due| {
                    due.checked_duration_since(Instant::now())
                        .unwrap_or_default()
                });
                [
                    arp_due,
                    self.playback.time_until_next_scheduled_midi(),
                    self.playback.time_until_next_pulse(),
                ]
                .into_iter()
                .flatten()
                .fold(Duration::from_millis(4), Duration::min)
            };
            match rx.recv_timeout(wait) {
                Ok(command) => self.handle_command_batch(command, &rx),
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
        while let Ok(command) = rx.recv() {
            if let Err(err) = self.handle_command(command) {
                self.handle_error(err);
            }
        }
        if let Err(err) = self.prepare_for_exit() {
            self.handle_error(err);
        }
    }

    fn maybe_advance(&mut self) -> Result<(), String> {
        #[cfg(debug_assertions)]
        let started_at = Instant::now();
        let output = advance_runtime_clock(
            &mut self.playback,
            &mut self.runner,
            &mut self.adapter,
            &mut self.last_advance_at,
            self.last_snapshot_cadence_at,
            Instant::now(),
        )?;
        if let Some(output) = output {
            #[cfg(debug_assertions)]
            self.perf.record_advance(started_at.elapsed());
            self.emit_runtime_output(output)?;
        }
        self.maybe_dispatch_xy_glide(Instant::now())
    }

    fn maybe_dispatch_xy_glide(&mut self, now: Instant) -> Result<(), String> {
        match dispatch_due_runner_tick(
            &mut self.playback,
            &mut self.runner,
            &mut self.adapter,
            &mut self.last_xy_glide_tick_at,
            now,
        )? {
            Some(output) => self.emit_runtime_output(output),
            None => Ok(()),
        }
    }

    fn maybe_refresh_ui(&mut self) -> Result<(), String> {
        if self.is_internal_playing() {
            self.last_ui_refresh_at = Instant::now();
            return Ok(());
        }
        let now = Instant::now();
        let timed_snapshot_due =
            timed_display_snapshot_due(now, self.last_snapshot_cadence_at, &self.runner);
        if !timed_snapshot_due
            && now.duration_since(self.last_ui_refresh_at).as_millis()
                < u128::from(RUNTIME_UI_REFRESH_MS)
        {
            return Ok(());
        }
        self.last_ui_refresh_at = now;
        let source = self.playback.config().sync_source.clone();
        let output = self.playback.dispatch(
            playback_runtime::RuntimeDispatchInput::HostMessage(HostMessage::TransportPulseStep {
                pulses: 0,
                source,
                at_ppqn_pulse: None,
                request_snapshot: Some(true),
            }),
            &mut self.runner,
            &mut self.adapter,
        )?;
        self.emit_runtime_output(output)
    }

    fn handle_midi_realtime(
        &mut self,
        bytes: Vec<u8>,
        received_at: Instant,
    ) -> Result<playback_runtime::RuntimeIngest, String> {
        self.playback.handle_midi_realtime_bytes_with_output(
            &bytes,
            Some(received_at),
            &mut self.runner,
            &mut self.adapter,
        )
    }

    fn initialize_host_state(&mut self) -> Result<(), String> {
        let output = load_startup_stores(&mut self.playback, &mut self.runner, &mut self.adapter)?;
        self.emit_runtime_output(output)
    }

    fn flush_deferred_host_work(&mut self) -> Result<(), String> {
        let runner_messages = self.runner.flush_deferred_menu_apply()?;
        if !runner_messages.is_empty() {
            let output = self.playback.dispatch_runner_messages(
                runner_messages,
                &mut self.runner,
                &mut self.adapter,
            )?;
            self.emit_runtime_output(output)?;
        }
        let follow_ups = match self.adapter.flush_due_default_save() {
            Ok(follow_ups) => follow_ups,
            Err(error) => {
                self.handle_persistence_error(error);
                Vec::new()
            }
        };
        if follow_ups.is_empty() {
            return Ok(());
        }
        for message in follow_ups {
            let output = self.playback.dispatch(
                playback_runtime::RuntimeDispatchInput::HostMessage(message),
                &mut self.runner,
                &mut self.adapter,
            )?;
            self.emit_runtime_output(output)?;
        }
        Ok(())
    }

    fn observe_accepted_snapshot_revision(&mut self) {
        observe_accepted_snapshot_revision(
            Instant::now(),
            &mut self.last_snapshot_cadence_at,
            &mut self.last_observed_snapshot_revision,
            self.playback.last_snapshot_revision(),
        );
    }
}

/// Loads the stores, then builds the menu once even when a load failed.
pub(crate) fn load_startup_stores(
    playback: &mut PlaybackRuntime,
    runner: &mut NativeRunner,
    adapter: &mut DesktopPlaybackHostAdapter,
) -> Result<playback_runtime::RuntimeIngest, String> {
    let output = playback.dispatch_runner_messages(
        vec![RunnerMessage::startup_store_loads()],
        runner,
        adapter,
    );
    runner.finish_startup_load();
    output
}

/// Moves the runtime clock by the real time passed in every transport state, as the boards do, so
/// a scheduled One-Shot MIDI end falls due while the transport rests; only internal play steps
/// the transport.
fn advance_runtime_clock<H: HostAdapter>(
    playback: &mut PlaybackRuntime,
    runner: &mut NativeRunner,
    host: &mut H,
    last_advance_at: &mut Instant,
    last_snapshot_cadence_at: Instant,
    now: Instant,
) -> Result<Option<RuntimeIngest>, String> {
    let elapsed = now.duration_since(*last_advance_at);
    if elapsed.is_zero() {
        return Ok(None);
    }
    *last_advance_at = now;
    if !is_internal_playing(playback) {
        let output = playback.advance_duration_with_output(elapsed, runner, host)?;
        let quiet = output.messages.is_empty() && output.follow_ups.is_empty();
        return Ok((!quiet).then_some(output));
    }
    let timed_snapshot_due = timed_display_snapshot_due(now, last_snapshot_cadence_at, runner);
    if timed_snapshot_due
        || periodic_snapshot_due(
            now,
            last_snapshot_cadence_at,
            Duration::from_millis(PLAYING_SNAPSHOT_INTERVAL_MS),
        )
    {
        playback.request_next_snapshot();
    }
    playback
        .advance_duration_with_output(elapsed, runner, host)
        .map(Some)
}

/// Ticks the runner between clock pulses for an XY glide, or for an Arp turn due while the
/// transport does not play.
fn dispatch_due_runner_tick<H: HostAdapter>(
    playback: &mut PlaybackRuntime,
    runner: &mut NativeRunner,
    host: &mut H,
    last_xy_glide_tick_at: &mut Instant,
    now: Instant,
) -> Result<Option<RuntimeIngest>, String> {
    let arp_due = runner.next_arp_deadline().is_some_and(|due| due <= now);
    if !arp_due && !xy_glide_tick_due(now, *last_xy_glide_tick_at, runner.next_xy_glide_deadline())
    {
        return Ok(None);
    }
    *last_xy_glide_tick_at = now;
    playback.dispatch_runtime_tick(runner, host).map(Some)
}

fn is_internal_playing(playback: &PlaybackRuntime) -> bool {
    playback.config().sync_source == SyncSource::Internal
        && playback
            .last_status()
            .is_some_and(|status| status.transport == RuntimeTransportState::Playing)
}

fn desktop_playback_runtime() -> PlaybackRuntime {
    let mut playback = PlaybackRuntime::new(playback_runtime::RuntimeConfig {
        bpm: 120.0,
        sync_source: playback_runtime::SyncSource::Internal,
        midi_clock_out_enabled: false,
        midi_out_enabled: false,
        midi_out_internal_channels: 0,
        midi_echo_guard: true,
    });
    playback.set_sequenced_output_delay(DESKTOP_SEQUENCED_OUTPUT_DELAY);
    playback
}

fn observe_accepted_snapshot_revision(
    now: Instant,
    last_snapshot_cadence_at: &mut Instant,
    last_observed_snapshot_revision: &mut u64,
    snapshot_revision: u64,
) -> bool {
    if snapshot_revision == *last_observed_snapshot_revision {
        return false;
    }
    *last_observed_snapshot_revision = snapshot_revision;
    *last_snapshot_cadence_at = now;
    true
}

fn periodic_snapshot_due(
    now: Instant,
    last_snapshot_cadence_at: Instant,
    interval: Duration,
) -> bool {
    now.duration_since(last_snapshot_cadence_at) >= interval
}

fn timed_display_snapshot_due(
    now: Instant,
    last_snapshot_cadence_at: Instant,
    runner: &NativeRunner,
) -> bool {
    runner
        .next_timed_display_snapshot_deadline_after(Some(last_snapshot_cadence_at))
        .is_some_and(|deadline| now >= deadline)
}

fn xy_glide_tick_due(now: Instant, last_tick_at: Instant, deadline: Option<Instant>) -> bool {
    deadline.is_some() && now.duration_since(last_tick_at) >= XY_GLIDE_TICK
}
