use super::{
    request_worker_dispatch, request_worker_exit_preparation, DISPATCH_REPLY_TIMEOUT,
    EXIT_PREPARATION_TIMEOUT,
};
use crate::runtime_worker::tests::ChannelEmitter;
use crate::runtime_worker::WorkerCommand;
use playback_runtime::HostMessage;
use serde_json::Value;
use std::sync::mpsc;

fn assert_worker_stopped_status(messages: &[Value]) {
    let [message] = messages else {
        panic!("expected one runtime status, got {messages:?}");
    };
    assert_eq!(message["type"], "runtime_status");
    assert_eq!(message["status"]["state"], "error");
    let error = &message["status"]["error"];
    assert_eq!(error["domain"], "runtime");
    assert_eq!(error["operation"], "runtime_dispatch");
    assert!(error["message"]
        .as_str()
        .is_some_and(|message| message.contains("restart")));
}

#[test]
fn a_dispatch_to_a_stopped_worker_sends_a_visible_runtime_error() {
    let (worker_tx, worker_rx) = mpsc::channel::<WorkerCommand>();
    drop(worker_rx);
    let (batch_tx, batches) = mpsc::channel();

    request_worker_dispatch(
        &worker_tx,
        &ChannelEmitter(batch_tx),
        HostMessage::MidiRealtimeStop,
        DISPATCH_REPLY_TIMEOUT,
    )
    .expect("a stopped worker is reported as a runtime status");

    assert_worker_stopped_status(&batches.recv().unwrap());
}

#[test]
fn a_worker_that_dies_before_replying_sends_a_visible_runtime_error() {
    let (worker_tx, worker_rx) = mpsc::channel::<WorkerCommand>();
    let worker = std::thread::spawn(move || {
        let command = worker_rx.recv().expect("dispatch");
        drop(command);
    });
    let (batch_tx, batches) = mpsc::channel();

    request_worker_dispatch(
        &worker_tx,
        &ChannelEmitter(batch_tx),
        HostMessage::MidiRealtimeStop,
        DISPATCH_REPLY_TIMEOUT,
    )
    .expect("a dead worker is reported as a runtime status");

    worker.join().unwrap();
    assert_worker_stopped_status(&batches.recv().unwrap());
}

#[test]
fn a_worker_error_passes_through() {
    let (worker_tx, worker_rx) = mpsc::channel::<WorkerCommand>();
    let worker = std::thread::spawn(move || {
        let Ok(WorkerCommand::Dispatch(_, reply)) = worker_rx.recv() else {
            panic!("expected a dispatch");
        };
        reply.send(Err("refused".into())).unwrap();
    });
    let (batch_tx, batches) = mpsc::channel();

    let answer = request_worker_dispatch(
        &worker_tx,
        &ChannelEmitter(batch_tx),
        HostMessage::MidiRealtimeStop,
        DISPATCH_REPLY_TIMEOUT,
    );

    worker.join().unwrap();
    assert_eq!(answer, Err("refused".into()));
    assert!(batches.try_recv().is_err());
}

#[test]
fn exit_waits_for_the_worker_to_finish_its_exit_work() {
    let (worker_tx, worker_rx) = mpsc::channel::<WorkerCommand>();
    let worker = std::thread::spawn(move || {
        let Ok(WorkerCommand::PrepareExit(done)) = worker_rx.recv() else {
            panic!("expected exit preparation");
        };
        done.send(()).unwrap();
    });

    assert!(request_worker_exit_preparation(
        &worker_tx,
        EXIT_PREPARATION_TIMEOUT
    ));
    worker.join().unwrap();
}

#[test]
fn exit_does_not_wait_for_a_stopped_worker() {
    let (worker_tx, worker_rx) = mpsc::channel::<WorkerCommand>();
    drop(worker_rx);

    assert!(!request_worker_exit_preparation(
        &worker_tx,
        EXIT_PREPARATION_TIMEOUT
    ));
}
