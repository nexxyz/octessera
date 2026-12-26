//! The audio thread's output loop on fake outputs, which "play" once opened.
use super::{load_pick, save_pick, serve_output, OutputLink, OutputReport, OutputRequest};
use playback_runtime::RuntimeStoreResult;
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::sync::mpsc;

struct Rig {
    pick_path: PathBuf,
    listed: Vec<&'static str>,
    refused: Vec<&'static str>,
    stalls: bool,
}

struct Outcome {
    opened: Vec<String>,
    lists: usize,
    statuses: Vec<(Vec<String>, Option<String>, Option<String>)>,
    failures: Vec<String>,
    saved: Option<String>,
}

impl Rig {
    fn new(name: &str, saved: Option<&str>) -> Self {
        let dir = std::env::temp_dir().join(format!("octessera-out-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let pick_path = dir.join("pick.json");
        save_pick(&pick_path, saved);
        Self {
            pick_path,
            listed: vec!["Speakers", "USB"],
            refused: Vec::new(),
            stalls: false,
        }
    }

    /// Serves `requests`, then ends; with `stalls`, first waits for a check that finds no pull.
    fn run(&self, requests: Vec<OutputRequest>) -> Outcome {
        let (request_tx, request_rx) = mpsc::channel();
        let (report_tx, report_rx) = mpsc::channel();
        for request in requests {
            request_tx.send(request).unwrap();
        }
        let request_tx = Cell::new(self.stalls.then_some(request_tx));
        let (opened, lists) = (RefCell::new(Vec::new()), Cell::new(0));
        let failures = RefCell::new(Vec::new());
        serve_output(
            &OutputLink {
                request_rx,
                report_tx,
                pick_path: self.pick_path.clone(),
            },
            || {
                lists.set(lists.get() + 1);
                let named = self.listed.iter().map(|name| ((*name).to_owned(), *name));
                named.collect()
            },
            |device: Option<&&str>| {
                let name = device.copied().unwrap_or("default");
                if self.refused.contains(&name) {
                    return Err(format!("{name} refused"));
                }
                opened.borrow_mut().push(name.to_owned());
                Ok(|| ())
            },
            || {
                request_tx.take();
                0
            },
            |error| failures.borrow_mut().push(error),
        );
        let statuses = report_rx.try_iter().filter_map(|report| match report {
            OutputReport::Status(RuntimeStoreResult::AudioOutputStatus {
                outputs,
                playing,
                message,
                ..
            }) => Some((outputs, playing, message)),
            _ => None,
        });
        Outcome {
            opened: opened.into_inner(),
            lists: lists.get(),
            statuses: statuses.collect(),
            failures: failures.into_inner(),
            saved: load_pick(&self.pick_path),
        }
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(self.pick_path.parent().unwrap());
    }
}

fn pick(name: &str) -> OutputRequest {
    OutputRequest::Pick(Some(name.into()))
}

fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).into()).collect()
}

#[test]
fn a_pick_plays_toasts_and_is_saved_and_a_refused_one_changes_nothing() {
    let mut rig = Rig::new("pick", None);
    let outcome = rig.run(vec![pick("USB")]);
    assert_eq!(outcome.opened, ["default", "USB"]);
    assert_eq!(
        outcome.statuses,
        [(
            names(&["Speakers", "USB"]),
            Some("USB".into()),
            Some("Audio Out: USB".into())
        )]
    );
    assert_eq!(outcome.saved.as_deref(), Some("USB"));

    rig.refused.push("Speakers");
    let outcome = rig.run(vec![pick("Speakers")]);
    assert_eq!(outcome.opened, ["USB"]);
    let (_, playing, message) = outcome.statuses.last().unwrap();
    assert_eq!(playing.as_deref(), Some("USB"));
    assert_eq!(message.as_deref(), Some("Audio Out failed"));
    assert_eq!(outcome.saved.as_deref(), Some("USB"));
    assert!(outcome.failures.is_empty());
}

#[test]
fn quick_clicks_open_only_the_last_output_and_list_once() {
    let rig = Rig::new("clicks", None);
    let outcome = rig.run(vec![
        pick("USB"),
        OutputRequest::Pick(None),
        pick("Speakers"),
        OutputRequest::ForgetPick,
        pick("USB"),
    ]);
    assert_eq!(outcome.opened, ["default", "Speakers", "default", "USB"]);
    assert_eq!(outcome.lists, 3);
    assert_eq!(outcome.saved.as_deref(), Some("USB"));
}

#[test]
fn a_lost_pick_moves_to_the_default_and_stays_saved() {
    let mut rig = Rig::new("lost", Some("USB"));
    rig.stalls = true;
    let outcome = rig.run(Vec::new());
    assert_eq!(outcome.opened, ["USB", "default"]);
    let (_, playing, message) = outcome.statuses.last().unwrap();
    assert_eq!(playing.as_deref(), None);
    assert_eq!(message.as_deref(), Some("Audio Out lost"));
    assert_eq!(outcome.saved.as_deref(), Some("USB"));
    assert!(outcome.failures.is_empty());
}

#[test]
fn a_lost_pick_without_a_default_reports_that_nothing_plays() {
    let mut rig = Rig::new("none", Some("USB"));
    rig.stalls = true;
    rig.refused.push("default");
    let outcome = rig.run(Vec::new());
    let (_, playing, message) = outcome.statuses.last().unwrap();
    assert_eq!((playing, message), (&None, &None));
    assert_eq!(
        outcome.failures,
        ["Audio output stopped. Press Play to reopen it."]
    );
}

#[test]
fn a_lost_default_waits_for_play() {
    let mut rig = Rig::new("default", None);
    rig.stalls = true;
    let outcome = rig.run(Vec::new());
    assert_eq!(outcome.opened, ["default"]);
    assert_eq!(outcome.failures.len(), 1);
}

#[test]
fn the_playing_output_is_listed_even_when_the_computer_leaves_it_out() {
    let (request_tx, request_rx) = mpsc::channel();
    let (report_tx, report_rx) = mpsc::channel();
    for request in [pick("USB"), OutputRequest::List] {
        request_tx.send(request).unwrap();
    }
    drop(request_tx);
    let rig = Rig::new("busy", None);
    let link = OutputLink {
        request_rx,
        report_tx,
        pick_path: rig.pick_path.clone(),
    };
    let listed = Cell::new(vec![("USB".to_owned(), ())]);
    serve_output(&link, || listed.take(), |_| Ok(|| ()), || 0, |_| {});
    let last = report_rx.try_iter().last();
    let Some(OutputReport::Status(RuntimeStoreResult::AudioOutputStatus { outputs, .. })) = last
    else {
        panic!("no status");
    };
    assert_eq!(outputs, ["USB"]);
}
