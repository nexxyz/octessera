//! What both hosts report for one MIDI port after a pick or a reconnect.

use crate::{MidiPortDirection, RuntimeStoreResult};

/// The status of `port`: its connect `error` fails it; a remembered port that is `unplugged`
/// stays picked without an error and reads `not connected`. `selected` is the host's remembered
/// (out, in) pair, and `answers_pick` marks a pick's answer rather than a reconnect's.
pub fn midi_port_status(
    port: MidiPortDirection,
    error: Option<String>,
    unplugged: bool,
    selected: (Option<String>, Option<String>),
    answers_pick: bool,
) -> RuntimeStoreResult {
    let (ok, message) = match error {
        Some(error) => (false, Some(error)),
        None if unplugged => (true, Some("not connected".to_string())),
        None => (true, None),
    };
    RuntimeStoreResult::MidiStatus {
        ok,
        message,
        selected_out_id: selected.0,
        selected_in_id: selected.1,
        port: Some(port),
        answers_pick,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok_and_message(result: RuntimeStoreResult) -> (bool, Option<String>) {
        match result {
            RuntimeStoreResult::MidiStatus { ok, message, .. } => (ok, message),
            other => panic!("not a MIDI status: {other:?}"),
        }
    }

    #[test]
    fn an_error_fails_and_an_unplugged_port_is_not_connected() {
        let status = |error: Option<&str>, unplugged| {
            ok_and_message(midi_port_status(
                MidiPortDirection::In,
                error.map(String::from),
                unplugged,
                (None, Some("name:Keys".into())),
                true,
            ))
        };
        assert_eq!(status(Some("busy"), true), (false, Some("busy".into())));
        assert_eq!(status(None, true), (true, Some("not connected".into())));
        assert_eq!(status(None, false), (true, None));
    }
}
