//! What both hosts tell the runtime about their MIDI: a port's status after a pick or a
//! reconnect, a Panic's status, and the keys a closed MIDI In lets up.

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

/// The status a Panic answers with: `Panic sent`, or its error. `selected` is the host's
/// remembered (out, in) pair.
pub fn midi_panic_status(
    result: Result<(), String>,
    selected: (Option<String>, Option<String>),
) -> RuntimeStoreResult {
    RuntimeStoreResult::MidiStatus {
        ok: result.is_ok(),
        message: Some(result.err().unwrap_or_else(|| "Panic sent".into())),
        selected_out_id: selected.0,
        selected_in_id: selected.1,
        port: None,
        answers_pick: false,
    }
}

/// What a keyboard that is gone gets, as (channel, controller): All Notes Off, then Reset All
/// Controllers on every channel, so the keys it held go up and its wheels rest.
pub(crate) fn keyboard_gone() -> impl Iterator<Item = (u8, u8)> {
    (0..16).flat_map(|channel| [(channel, 123), (channel, 121)])
}

/// Sends the runtime `keyboard_gone` once a MIDI In connection is closed.
pub fn release_closed_midi_input_keys(handler: &dyn Fn(Vec<u8>)) {
    for (channel, controller) in keyboard_gone() {
        handler(vec![0xB0 | channel, controller, 0]);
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
