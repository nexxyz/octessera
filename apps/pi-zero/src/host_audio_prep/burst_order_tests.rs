use crate::audio::AudioService;
use playback_runtime::audio_prep::{run_audio_prep_worker, AudioPrepHost, AudioPrepQueue};
use playback_runtime::{HostMessage, RuntimeAdapterError, RuntimeStoreResult, SampleLoadError};
use realtime_engine::synth::SampleBuffer;
use rodio_engine_source::EngineEvent;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

const SAMPLE_A: &str = "samples/Drum/kick/347166__dvbeats__kick-drum-1.wav";
const SAMPLE_B: &str = "samples/Drum/kick/266764__hard3eat__synth-kick-3.wav";

fn samples_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../samples")
}

fn full(volume: u8) -> serde_json::Value {
    serde_json::json!({
        "masterVolume": volume,
        "instruments": [{ "type": "synth" }],
        "mixer": { "buses": [], "master": { "slots": [] } }
    })
}

fn enqueue_burst(audio: &AudioService) {
    let synth = || serde_json::json!({ "type": "synth" });
    let sampler = serde_json::json!({
        "type": "sampler",
        "sample": { "slots": [{ "path": SAMPLE_A }] }
    });
    let dir = samples_dir;
    let preview = |slot, path: &str| {
        audio
            .prep
            .enqueue_sample_preview(slot, path.into(), 90, dir())
            .unwrap()
    };
    audio
        .prep
        .enqueue_instrument_slot(0, 1, synth(), dir())
        .unwrap();
    preview(0, SAMPLE_A);
    audio
        .prep
        .enqueue_instrument_slot(1, 2, synth(), dir())
        .unwrap();
    preview(0, SAMPLE_B);
    audio
        .prep
        .enqueue_global_fx_slot(0, 3, "eq".into(), Default::default())
        .unwrap();
    audio
        .prep
        .enqueue_full_config(1, 4, None, full(10), dir())
        .unwrap();
    audio
        .prep
        .enqueue_instrument_slot(1, 5, synth(), dir())
        .unwrap();
    audio
        .prep
        .enqueue_instrument_slot(1, 6, synth(), dir())
        .unwrap();
    preview(0, SAMPLE_A);
    audio
        .prep
        .enqueue_fx_bus_slot(0, 0, 7, "delay".into(), Default::default())
        .unwrap();
    audio
        .prep
        .enqueue_full_config(2, 8, None, full(20), dir())
        .unwrap();
    audio
        .prep
        .enqueue_full_config(3, 9, None, full(30), dir())
        .unwrap();
    audio
        .prep
        .enqueue_instrument_slot(2, 10, sampler, dir())
        .unwrap();
    preview(2, SAMPLE_B);
    audio
        .prep
        .enqueue_instrument_slot(1, 11, synth(), dir())
        .unwrap();
    audio
        .prep
        .enqueue_instrument_slot(1, 12, synth(), dir())
        .unwrap();
    preview(0, SAMPLE_A);
    audio
        .prep
        .enqueue_fx_bus_slot(0, 0, 13, "delay".into(), Default::default())
        .unwrap();
    audio
        .prep
        .enqueue_global_fx_slot(0, 14, "eq".into(), Default::default())
        .unwrap();
}

/// Passes each prepared event on to the host's engine send and records it in the order the worker
/// sent it, previews included, since a preview travels in an engine lane of its own.
struct RecordingHost<H> {
    inner: H,
    sent: Arc<Mutex<Vec<EngineEvent>>>,
}

impl<H: AudioPrepHost> AudioPrepHost for RecordingHost<H> {
    type SampleRoot = H::SampleRoot;

    fn load_sample(
        &self,
        root: &H::SampleRoot,
        path: &str,
    ) -> Result<SampleBuffer, SampleLoadError> {
        self.inner.load_sample(root, path)
    }

    fn send_prepared(&self, event: EngineEvent) -> Result<(), RuntimeAdapterError> {
        self.sent.lock().unwrap().push(event.clone());
        self.inner.send_prepared(event)
    }
}

/// The prepared events the worker sent once it has worked through the whole burst.
fn delivered<R>(
    queue: &AudioPrepQueue<R>,
    sent: &Mutex<Vec<EngineEvent>>,
    sample_lengths: [usize; 2],
) -> Vec<String> {
    let hung_at = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while !queue.is_drained() {
        assert!(
            std::time::Instant::now() < hung_at,
            "audio prep worker never drained the burst"
        );
        std::thread::yield_now();
    }
    let label = |len| match sample_lengths.iter().position(|&known| known == len) {
        Some(0) => "A",
        Some(_) => "B",
        None => "?",
    };
    sent.lock()
        .unwrap()
        .iter()
        .map(|event| match event {
            EngineEvent::SetPreparedAudioConfig { generation, .. } => format!("full g{generation}"),
            EngineEvent::SetPreparedInstrumentOwner {
                instrument_slot,
                generation,
                sample_bank,
                ..
            } => format!(
                "instrument s{instrument_slot} g{generation}{}",
                if sample_bank.is_some() { " bank" } else { "" }
            ),
            EngineEvent::PreviewSample {
                instrument_slot,
                generation,
                buffer,
                ..
            } => format!(
                "preview s{instrument_slot} g{generation} {}",
                label(buffer.samples.len())
            ),
            EngineEvent::SetPreparedFxBusSlot {
                bus_index,
                slot_index,
                generation,
                ..
            } => format!("fx bus b{bus_index} s{slot_index} g{generation}"),
            EngineEvent::SetPreparedGlobalFxSlot {
                slot_index,
                generation,
                ..
            } => format!("global fx s{slot_index} g{generation}"),
            _ => "other".into(),
        })
        .collect()
}

fn sample_label(path: &str) -> &'static str {
    match path {
        SAMPLE_A => "A",
        SAMPLE_B => "B",
        _ => "?",
    }
}

fn result_label(result: RuntimeStoreResult) -> String {
    match result {
        RuntimeStoreResult::Identified { result, .. } => result_label(*result),
        RuntimeStoreResult::OperationSucceeded { revision, .. } => {
            format!("audio ok r{}", revision.unwrap_or_default())
        }
        RuntimeStoreResult::SamplesLoaded {
            instrument_slot,
            paths,
        } => format!(
            "loaded s{instrument_slot} {}",
            sample_label(&paths.join(","))
        ),
        RuntimeStoreResult::SamplePreviewStarted { path, .. } => {
            format!("preview started {}", sample_label(&path))
        }
        other => format!("{other:?}"),
    }
}

#[test]
fn a_burst_reaches_the_engine_in_order() {
    let root = crate::test_temp_dir::unique_temp_path("octessera-pi-prep-burst");
    let (audio, control_rx, _events, result_tx) =
        crate::audio::test_service_with_recording_dir(root.join("recordings"));
    let lengths = [SAMPLE_A, SAMPLE_B].map(|path| {
        audio
            .load_sample(&samples_dir(), path)
            .unwrap()
            .samples
            .len()
    });
    enqueue_burst(&audio);
    let sent = Arc::new(Mutex::new(Vec::new()));
    let host = RecordingHost {
        inner: audio.clone(),
        sent: sent.clone(),
    };
    std::thread::spawn(move || run_audio_prep_worker(control_rx, host, result_tx));

    assert_eq!(
        delivered(&audio.prep, &sent, lengths),
        [
            "full g9",
            "instrument s2 g10 bank",
            "instrument s1 g11",
            "instrument s1 g12",
            "preview s0 g9 A",
            "fx bus b0 s0 g13",
            "global fx s0 g14",
        ]
    );
    let results: Vec<_> = audio
        .drain_prep_results(64)
        .into_iter()
        .map(|message| match message {
            HostMessage::RuntimeResult { result } => result_label(result),
            other => format!("{other:?}"),
        })
        .collect();
    assert_eq!(results, ["audio ok r3", "loaded s2 A", "preview started A"]);
    let _ = std::fs::remove_dir_all(root);
}
