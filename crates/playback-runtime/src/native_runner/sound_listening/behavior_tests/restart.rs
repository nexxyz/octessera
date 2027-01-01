use super::*;

/// A MIDI Start or a resync while playing starts the song over, not the sound: the layer's first
/// step hears what goes on sounding.
#[test]
fn a_restart_while_playing_keeps_listening() {
    for resync in [false, true] {
        let tap = private_tap();
        let mut runner = listening("volumes", tap);
        runner.test_set_midi_enabled(true);
        runner.midi.respond_to_start_stop = true;
        runner.transport.sync_source = SyncSource::External;
        let clock = |runner: &mut NativeRunner| {
            let clock = HostMessage::MidiRealtimeClock {
                pulses: 1,
                arrival: None,
            };
            runner.send(clock).unwrap();
        };
        press_play_key(&mut runner);
        for _ in 0..96 {
            strike(tap, false);
            clock(&mut runner);
        }
        assert_ne!(heights(&runner), [0; 8]);
        if resync {
            runner.transport.pending_resync = true;
        } else {
            runner.send(HostMessage::MidiRealtimeStart).unwrap();
        }
        clock(&mut runner);
        assert_eq!(runner.transport.current_ppqn_pulse, 0, "resync {resync}");
        assert_ne!(heights(&runner), [0; 8], "resync {resync}");
    }
}
