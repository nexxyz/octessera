use super::super::super::super::routing_tree::worker::RoutingTreeOwnerData;
use super::super::super::super::SynthEngine;
use super::*;
use crossbeam_channel::bounded;

fn completion(parity: usize) -> CompletedEnvelope {
    CompletedEnvelope {
        owner: OwnerEnvelope {
            parity,
            bus_carriers: std::array::from_fn(|_| None),
            routing_tree: RoutingTreeOwnerData::new(&SynthEngine::new(48_000)),
        },
        stamp: super::super::super::super::source_worker_protocol::WorkStamp {
            quantum_sequence: 1,
            frames: 128,
            base_sample_clock: 0,
        },
        render_ok: true,
        dsp_duration_ns: 0,
    }
}

#[test]
fn full_completion_is_preserved_in_worker_exit() {
    let (done_tx, done_rx) = bounded(1);
    done_tx.try_send(completion(0)).expect("queued completion");
    assert!(send_completion(&done_tx, completion(0)).is_some());
    assert!(done_rx.try_recv().is_ok());
}

#[test]
fn disconnected_completion_is_preserved_in_worker_exit() {
    let (done_tx, done_rx) = bounded(1);
    drop(done_rx);
    assert!(send_completion(&done_tx, completion(1)).is_some());
}
