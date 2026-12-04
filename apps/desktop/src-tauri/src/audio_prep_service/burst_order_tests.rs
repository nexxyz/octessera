use super::*;
use playback_runtime::RuntimeStoreResult;
use rodio_engine_source::{event_queue, EngineEvent, EngineEventReceiver};
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Mutex};

const SAMPLE_A: &str = "samples/Drum/kick/347166__dvbeats__kick-drum-1.wav";
const SAMPLE_B: &str = "samples/Drum/kick/266764__hard3eat__synth-kick-3.wav";

fn full(volume: u8) -> Value {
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
    let accepted = |result| assert_eq!(result, AudioPrepEnqueueResult::Accepted);
    let preview =
        |slot, path: &str| accepted(control.enqueue_sample_preview(slot, path.into(), 90));
    accepted(control.enqueue_instrument_slot(0, 1, synth()));
    preview(0, SAMPLE_A);
    accepted(control.enqueue_instrument_slot(1, 2, synth()));
    preview(0, SAMPLE_B);
    accepted(control.enqueue_global_fx_slot(0, 3, "eq".into(), Default::default()));
    accepted(control.enqueue_full_config(1, 4, None, full(10)));
    accepted(control.enqueue_instrument_slot(1, 5, synth()));
    accepted(control.enqueue_instrument_slot(1, 6, synth()));
    preview(0, SAMPLE_A);
    accepted(control.enqueue_fx_bus_slot(0, 0, 7, "delay".into(), Default::default()));
    accepted(control.enqueue_full_config(2, 8, None, full(20)));
    accepted(control.enqueue_full_config(3, 9, None, full(30)));
    accepted(control.enqueue_instrument_slot(2, 10, sampler));
    preview(2, SAMPLE_B);
    accepted(control.enqueue_instrument_slot(1, 11, synth()));
    accepted(control.enqueue_instrument_slot(1, 12, synth()));
    preview(0, SAMPLE_A);
    accepted(control.enqueue_fx_bus_slot(0, 0, 13, "delay".into(), Default::default()));
    accepted(control.enqueue_global_fx_slot(0, 14, "eq".into(), Default::default()));
}

/// The prepared structural events in their engine order, up to the burst's last request.
fn delivered_until_last(events: &mut EngineEventReceiver) -> Vec<String> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    let mut delivered = Vec::new();
    loop {
        assert!(
            std::time::Instant::now() < deadline,
            "burst stalled: {delivered:?}"
        );
        let Ok(event) = events.try_recv() else {
            std::thread::yield_now();
            continue;
        };
        let entry = match event {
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
            _ => continue,
        };
        let last = entry == "global fx s0 g14";
        delivered.push(entry);
        if last {
            return delivered;
        }
    }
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
    let (request_tx, request_rx) = mpsc::sync_channel(AUDIO_PREP_QUEUE_CAPACITY);
    let (engine_tx, mut events) = event_queue();
    let (result_tx, result_rx) = mpsc::channel();
    let state = DesktopAudioPrepState {
        config_revision: Arc::new(AtomicU64::new(0)),
        synth_slots: Arc::new(Mutex::new([true; INSTRUMENT_SLOT_COUNT])),
        sample_decode_cache: SampleDecodeCache::new(),
        sample_bank_signature: Arc::new(Mutex::new(String::new())),
        generations: Arc::new(Mutex::new(AudioGenerationState::default())),
    };
    let control = DesktopAudioControl {
        tx: request_tx,
        config_revision: state.config_revision.clone(),
        next_sequence: Arc::new(AtomicU64::new(0)),
        next_preview_token: Arc::new(AtomicU64::new(0)),
        preview_latest: Arc::new(Mutex::new(None)),
        generations: state.generations.clone(),
        progress: Arc::default(),
        preview_prepare_gate: None,
    };
    enqueue_burst(&control);
    let worker_control = control.clone();
    std::thread::spawn(move || {
        audio_prep_worker::audio_control_loop(
            request_rx,
            engine_tx,
            result_tx,
            state,
            worker_control,
        )
    });

    assert_eq!(
        delivered_until_last(&mut events),
        [
            "instrument s0 g1",
            "instrument s1 g2",
            "global fx s0 g3",
            "full g9",
            "instrument s2 g10 bank",
            "instrument s1 g11",
            "instrument s1 g12",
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
    assert_eq!(results, ["preview started A", "audio ok r3", "loaded s2 A"]);
}
