//! The Sequencer's pages turned by hand, Prepare, Advance and the size of its canvas, set as the
//! menu or a binding does, playing or paused, some with a finger down on the grid across the change.
//! A press on a page
//! that does not play strikes nothing.

use super::super::*;
use super::menu_edits::number_if_shown;
use super::setup::SEQUENCER;
use super::Run;
use crate::native_runner::modulation::source::ModulationSourceId;
use platform_core::DeviceInput;

impl Run {
    pub(super) fn turn_pages(&mut self, at: &str, step: usize) {
        self.runner.catch_up_menu();
        let (x, y) = (self.rng.below(8) as usize, self.rng.below(4) as usize);
        let free = !self.fingers.contains_key(&(y * GRID_WIDTH + x));
        let finger = (free && self.rng.chance(40)).then(|| {
            self.lift_elsewhere(at, None, y * GRID_WIDTH + x, step);
            let pages = self.runner.layers[SEQUENCER].engine.state().pages();
            let plays = pages.is_none_or(|pages| pages.seen() == pages.playing);
            self.press(at, SEQUENCER, DeviceInput::GridPress { x, y });
            let struck = &self.runner.held_keys.trace.struck;
            assert!(plays || struck.is_empty(), "{at}: a silent page strikes");
            self.fingers.insert(y * GRID_WIDTH + x, SEQUENCER);
        });
        for _ in 0..=self.rng.below(2) {
            match self.rng.below(10) {
                0..4 => {
                    let page = 1 + self.rng.below(3) as i32;
                    self.page_setting(at, "pageX", json!(page));
                }
                4..7 => {
                    let on = self.rng.chance(50);
                    self.page_setting(at, "prepare", json!(on));
                }
                7..9 => {
                    let advance = [0, 3, 8][self.rng.below(3) as usize];
                    self.page_setting(at, "advanceSteps", json!(advance));
                }
                _ => {
                    let count = 1 + self.rng.below(3) as i32;
                    self.page_setting(at, "pagesX", json!(count));
                }
            }
            let messages = self.runner.messages_without_snapshot().unwrap();
            self.hear(at, &messages);
        }
        if finger.is_some() {
            let playing = self.runner.transport.transport == RuntimeTransportState::Playing;
            if playing && self.rng.chance(50) {
                self.pulse(&format!("{at}held"));
            }
            self.fingers.remove(&(y * GRID_WIDTH + x));
            self.press(at, SEQUENCER, DeviceInput::GridRelease { x, y });
        }
    }

    /// Prepare off and the pages turning by themselves again, two of them.
    pub(super) fn let_pages_turn(&mut self) {
        for (field, value) in [
            ("pagesX", json!(2)),
            ("prepare", json!(false)),
            ("advanceSteps", json!(8)),
        ] {
            self.page_setting("dark", field, value);
        }
        let pages = self.runner.layers[SEQUENCER].engine.state().pages();
        assert!(pages.is_some_and(|pages| pages.advances && pages.prepared.is_none()));
    }

    fn page_setting(&mut self, at: &str, field: &str, value: Value) {
        let key = format!("layers.{SEQUENCER}.build.sequencer.{field}");
        let several = self.runner.layers[SEQUENCER]
            .engine
            .state()
            .pages()
            .is_some_and(|pages| pages.count != (1, 1));
        if !several && field != "pagesX" || self.rng.chance(50) {
            self.send_page_cc(at, &key, &value);
            return;
        }
        let runner = &mut self.runner;
        runner.catch_up_menu();
        runner.select_active_layer(SEQUENCER).unwrap();
        match value {
            Value::Bool(on) => {
                assert!(runner.menu.focus_item_key(&key));
                runner.menu.state.editing = true;
                if runner.menu.set_bool_value_for_key(&key, on) {
                    runner.apply_or_schedule_menu_key(&key).unwrap();
                }
                runner.menu.state.editing = false;
            }
            value => {
                assert!(number_if_shown(
                    runner,
                    &key,
                    value.as_i64().unwrap() as i32
                ));
            }
        }
        runner.select_active_layer(self.selected).unwrap();
    }

    /// Sets the menu row `key` with one CC, on a channel no layer listens to, from a CC In slot that
    /// is bound for that CC alone.
    fn send_page_cc(&mut self, at: &str, key: &str, value: &Value) {
        let mut binding = match value.as_f64() {
            Some(number) => numeric_binding(key, number as i32, number as i32),
            None => numeric_binding(key, 0, 1),
        };
        if value.is_boolean() {
            binding.kind = "bool".into();
        }
        let position = if *value == false { 0 } else { 127 };
        self.runner.midi_cc_mappings[0].target = Some(binding);
        let cc = self.runner.midi_cc_mappings[0].cc;
        let change = crate::MidiControlChange::parse(&[0xBF, cc, position]).unwrap();
        let messages = self.runner.send(change.into()).unwrap();
        self.hear(at, &messages);
        let source = ModulationSourceId::midi_cc(0).unwrap();
        self.runner.clear_runtime_source_input(source);
        self.runner.midi_cc_mappings[0].target = None;
    }
}
