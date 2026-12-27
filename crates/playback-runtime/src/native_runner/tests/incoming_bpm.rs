//! Under external sync the BPM row shows the incoming tempo beside the set one, as a whole BPM,
//! while the clock runs, without a menu rebuild or a frame for every clock.

use super::*;
use crate::protocol::ClockArrival;
use std::time::{Duration, Instant};

const CLOCK_GAP: Duration = Duration::from_millis(250);

struct Clocked {
    runner: NativeRunner,
    now: Instant,
    /// Clocks that asked for a frame.
    frames: usize,
}

impl Clocked {
    fn new() -> Self {
        let now = Instant::now();
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        runner.skip_startup_splash();
        runner.test_set_display_time(now);
        runner.test_set_midi_enabled(true);
        runner.set_sync_source(SyncSource::External);
        assert!(runner.menu.focus_item_key("transport.bpm"));
        let mut clocked = Self {
            runner,
            now,
            frames: 0,
        };
        clocked.row();
        clocked
    }

    fn at(&mut self, now: Instant) {
        self.now = now;
        self.runner.test_set_display_time(now);
    }

    fn clocks(&mut self, bpm: f64, pulses: u32) {
        let pulse = Duration::from_secs_f64(60.0 / bpm / 24.0);
        for _ in 0..pulses {
            self.at(self.now + pulse);
            let generation = self.runner.display.transients.generation();
            self.runner
                .send(HostMessage::MidiRealtimeClock {
                    pulses: 1,
                    arrival: Some(ClockArrival {
                        at: self.now,
                        apart: Duration::ZERO,
                    }),
                })
                .unwrap();
            if self.runner.display.transients.generation() != generation {
                self.frames += 1;
            }
        }
    }

    /// The BPM row's value as the next frame shows it.
    fn row(&mut self) -> String {
        self.runner.messages_with_snapshot().unwrap();
        let menu = self.runner.menu.snapshot();
        let row = menu.selected_row.unwrap();
        assert_eq!(menu.line_keys[row].as_deref(), Some("transport.bpm"));
        let value = menu.rows[row].as_ref().unwrap().value.clone();
        assert!(menu.lines[row].ends_with(&value), "{}", menu.lines[row]);
        assert_eq!(menu.bar_values[row].is_none(), value.contains('('));
        value
    }
}

#[test]
fn the_bpm_row_shows_the_incoming_tempo_while_the_clock_runs() {
    let mut clocked = Clocked::new();
    let rebuilds = clocked.runner.menu.rebuild_count;
    assert_eq!(clocked.row(), "120bpm");

    clocked.clocks(98.0, 24);
    assert_eq!(clocked.row(), "120bpm", "before the first beat is timed");
    clocked.clocks(98.0, 1);
    assert_eq!(clocked.runner.menu.incoming_bpm, Some(98));
    assert_eq!(clocked.row(), "120bpm (98)");
    assert_eq!(clocked.frames, 1);

    clocked.clocks(98.0, 96 * 3);
    clocked.clocks(98.3, 96 * 3);
    assert_eq!(clocked.frames, 1, "a frame without a new whole BPM");
    assert_eq!(clocked.row(), "120bpm (98)");
    clocked.clocks(104.0, 96 * 2);
    assert_eq!(clocked.row(), "120bpm (104)");

    device_input(
        &mut clocked.runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    device_input(
        &mut clocked.runner,
        json!({ "type": "encoder_turn", "id": "main", "delta": 1 }),
    );
    let set = clocked.runner.transport.bpm;
    assert!(set > 120.0);
    assert_eq!(clocked.row(), format!("{set}bpm (104)"));

    let stop = clocked.now + CLOCK_GAP;
    let deadline = clocked
        .runner
        .next_display_state_deadline_after(Some(clocked.now));
    assert_eq!(deadline, Some(stop));
    clocked.at(stop - Duration::from_millis(1));
    assert_eq!(clocked.row(), format!("{set}bpm (104)"));
    clocked.at(stop);
    assert_eq!(clocked.row(), format!("{set}bpm"));
    assert_eq!(clocked.runner.menu.incoming_bpm, None);

    clocked.at(stop + Duration::from_secs(1));
    clocked.clocks(90.0, 24);
    assert_eq!(
        clocked.row(),
        format!("{set}bpm"),
        "the tempo before the stop"
    );
    clocked.clocks(90.0, 1);
    assert_eq!(clocked.row(), format!("{set}bpm (90)"));

    clocked.runner.set_sync_source(SyncSource::Internal);
    assert_eq!(clocked.row(), format!("{set}bpm"));
    assert_eq!(clocked.runner.menu.rebuild_count, rebuilds);
}
