use super::*;
use playback_runtime::RuntimeStoreResult;
use rodio_engine_source::event_queue;
use std::sync::{Arc, Mutex};

const SAMPLE_A: &str = "samples/Drum/kick/347166__dvbeats__kick-drum-1.wav";
const SAMPLE_B: &str = "samples/Drum/kick/266764__hard3eat__synth-kick-3.wav";

fn full(volume: u8) -> serde_json::Value {
    serde_json::json!({
        "masterVolume": volume,
        "instruments": [{ "type": "synth" }],
        "mixer": { "buses": [], "master": { "slots": [] } }
    })
}

fn enqueue_burst(control: &DesktopAudioControl) {
    let synth = || serde_json::json!({ "type": "synth" });
    let sampler = serde_json::json!({
        "type": "sampler",
        "sample": { "slots": [{ "path": SAMPLE_A }] }
    });
    let accepted = |result: Result<(), RuntimeAdapterError>| result.unwrap();
    let preview =
        |slot, path: &str| accepted(control.enqueue_sample_preview(slot, path.into(), 90, ()));
    accepted(control.enqueue_instrument_slot(0, 1, synth(), ()));
    preview(0, SAMPLE_A);
    accepted(control.enqueue_instrument_slot(1, 2, synth(), ()));
    preview(0, SAMPLE_B);
    accepted(control.enqueue_global_fx_slot(0, 3, "eq".into(), Default::default()));
    accepted(control.enqueue_full_config(1, 4, None, full(10), ()));
    accepted(control.enqueue_instrument_slot(1, 5, synth(), ()));
    accepted(control.enqueue_instrument_slot(1, 6, synth(), ()));
    preview(0, SAMPLE_A);
    accepted(control.enqueue_fx_bus_slot(0, 0, 7, "delay".into(), Default::default()));
    accepted(control.enqueue_full_config(2, 8, None, full(20), ()));
    accepted(control.enqueue_full_config(3, 9, None, full(30), ()));
    accepted(control.enqueue_instrument_slot(2, 10, sampler, ()));
    preview(2, SAMPLE_B);
    accepted(control.enqueue_instrument_slot(1, 11, synth(), ()));
    accepted(control.enqueue_instrument_slot(1, 12, synth(), ()));
    preview(0, SAMPLE_A);
    accepted(control.enqueue_fx_bus_slot(0, 0, 13, "delay".into(), Default::default()));
    accepted(control.enqueue_global_fx_slot(0, 14, "eq".into(), Default::default()));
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
    let hung_at = std::time::Instant::now() + crate::test_hang_guard::TEST_HANG_GUARD;
    while !queue.is_drained() {
        assert!(
            std::time::Instant::now() < hung_at,
            "audio prep worker never drained the burst"
        );
        std::thread::sleep(std::time::Duration::from_millis(1));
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
    let (engine_tx, _events) = event_queue();
    let (result_tx, result_rx) = mpsc::channel();
    let (control, receiver) = audio_prep_channel();
    enqueue_burst(&control);
    let inner = DesktopPrepHost {
        engine_tx,
        sample_decode_cache: SampleDecodeCache::new(),
    };
    let lengths =
        [SAMPLE_A, SAMPLE_B].map(|path| inner.load_sample(&(), path).unwrap().samples.len());
    let sent = Arc::new(Mutex::new(Vec::new()));
    let host = RecordingHost {
        inner,
        sent: sent.clone(),
    };
    std::thread::spawn(move || run_audio_prep_worker(receiver, host, result_tx));

    assert_eq!(
        delivered(&control, &sent, lengths),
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
    let results: Vec<_> = result_rx
        .try_iter()
        .map(|message| match message {
            HostMessage::RuntimeResult { result } => result_label(result),
            other => format!("{other:?}"),
        })
        .collect();
    assert_eq!(results, ["audio ok r3", "loaded s2 A", "preview started A"]);
}
