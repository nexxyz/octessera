use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use super::aux_auto_map::{custom_aux_slot, AuxBindingSource, AuxManualSlots};
use super::{NativeAuxBinding, NativeMenuAction, NativeRunner};
use crate::native_menu::section_labels::{key_home_section_color, section_color, BUILD_LABEL};
use crate::oled_frame::{OledAuxHint, OledAuxHints, OledHintLabel, OledHintSource};

const AUX_COUNT: usize = platform_core::AUX_ENCODER_COUNT;

/// Manual Aux slots with their labels, kept for the bindings they were resolved from: the
/// labels need menu lookups that are too slow for every display capture. Nothing is kept
/// while the menu is still unbuilt (the boards load the stores before building it), since
/// every turn label would resolve empty and stay that way. A binding whose
/// target no longer exists keeps its side with an empty label, so it shows no hint and still
/// hides the auto hint it overrides.
#[derive(Clone)]
pub(super) struct ManualAuxHintSlots {
    bindings: [Vec<Option<NativeAuxBinding>>; 2],
    audio_config_revision: u64,
    target_context: u64,
    slots: AuxManualSlots,
}

impl NativeRunner {
    /// What each Aux encoder does on the focused page, plain and Shift layer, for the footer.
    pub(super) fn aux_hints(&self) -> OledAuxHints {
        let ui = &self.display.ui;
        if !ui.aux_auto_hints && !ui.aux_manual_hints {
            return OledAuxHints::default();
        }
        let slots = self.effective_aux_map(&self.manual_aux_slots(), self.current_auto_aux_map());
        let hint = |layer: usize, index: usize| {
            let slot = &slots[layer * AUX_COUNT + index];
            OledAuxHint {
                turn: slot.turn.as_ref().and_then(|turn| {
                    let color = key_home_section_color(&turn.key);
                    let label = Self::aux_turn_label_with_target(turn);
                    self.hint_label(&label, color, slot.turn_source)
                }),
                click: slot.press.as_ref().and_then(|press| {
                    let color = action_home_color(&press.action);
                    self.hint_label(&press.label, color, slot.press_source)
                }),
            }
        };
        OledAuxHints {
            normal: std::array::from_fn(|index| hint(0, index)),
            shift: std::array::from_fn(|index| hint(1, index)),
        }
    }

    fn hint_label(
        &self,
        label: &str,
        color: u16,
        source: AuxBindingSource,
    ) -> Option<OledHintLabel> {
        let ui = &self.display.ui;
        let source = match source {
            AuxBindingSource::Auto if ui.aux_auto_hints => OledHintSource::Auto,
            AuxBindingSource::Custom if ui.aux_manual_hints => OledHintSource::Manual,
            _ => return None,
        };
        if label.is_empty() {
            return None;
        }
        Some(OledHintLabel {
            text: label.to_string(),
            color,
            source,
        })
    }

    /// The manual Aux slots with their labels, for the footer hints and the row caps.
    pub(super) fn manual_aux_slots(&self) -> AuxManualSlots {
        let target_context = self.aux_target_context();
        let current = |cached: &ManualAuxHintSlots| {
            cached.bindings[0] == self.aux_bindings
                && cached.bindings[1] == self.shift_aux_bindings
                && cached.audio_config_revision == self.audio_revisions.revision
                && cached.target_context == target_context
        };
        if let Some(cached) = self.display.manual_aux_hints.borrow().as_ref() {
            if current(cached) {
                return cached.slots.clone();
            }
        }
        let resolved = ManualAuxHintSlots {
            bindings: [self.aux_bindings.clone(), self.shift_aux_bindings.clone()],
            audio_config_revision: self.audio_revisions.revision,
            target_context,
            slots: [&self.aux_bindings, &self.shift_aux_bindings].map(|bindings| {
                std::array::from_fn(|index| {
                    let binding = bindings.get(index)?.as_ref()?;
                    Some(custom_aux_slot(
                        binding,
                        |key| self.aux_key_target_label(key).unwrap_or_default(),
                        |action| self.aux_action_target_label(action).unwrap_or_default(),
                    ))
                })
            }),
        };
        let slots = resolved.slots.clone();
        if self.menu.is_built() {
            *self.display.manual_aux_hints.borrow_mut() = Some(resolved);
        }
        slots
    }

    /// What decides which bound targets exist and what they are called: the layers' behaviors,
    /// the FX slot types and the instrument kinds, hashed so the check stays cheap on every
    /// capture.
    pub(in crate::native_runner) fn aux_target_context(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        self.active_behavior().id().hash(&mut hasher);
        for layer in &self.layers {
            layer.behavior_id.hash(&mut hasher);
        }
        for bus in &self.fx_buses {
            for slot in &bus.slots {
                slot.fx_type.hash(&mut hasher);
            }
        }
        self.global_fx_slots.hash(&mut hasher);
        for instrument in &self.instruments {
            instrument.kind.hash(&mut hasher);
        }
        hasher.finish()
    }

    /// The parts of `aux_target_context`, each as the prefix of the keys whose names read it and
    /// its hash; the active behavior names keys of no layer, so its prefix is every key's. A
    /// layer's Note Mapping Mode, which shows or hides its Vel Levels, names those too.
    pub(in crate::native_runner) fn aux_target_parts(&self) -> Vec<(String, u64)> {
        fn hash(part: impl Hash) -> u64 {
            let mut hasher = DefaultHasher::new();
            part.hash(&mut hasher);
            hasher.finish()
        }
        let layers = self.layers.iter().enumerate();
        let levels = layers.clone();
        let buses = self.fx_buses.iter().enumerate();
        let instruments = self.instruments.iter().enumerate();
        [
            (String::new(), hash(self.active_behavior().id())),
            ("mixer.master.".into(), hash(&self.global_fx_slots)),
        ]
        .into_iter()
        .chain(layers.map(|(index, layer)| (format!("layers.{index}."), hash(&layer.behavior_id))))
        .chain(levels.map(|(index, layer)| {
            let mode = layer.link.note_stamps.mode.wire_name();
            (
                format!("layers.{index}.link.pitch.velocityLevels."),
                hash(mode),
            )
        }))
        .chain(buses.map(|(index, bus)| {
            let types: Vec<_> = bus.slots.iter().map(|slot| &slot.fx_type).collect();
            (format!("mixer.buses.{index}."), hash(types))
        }))
        .chain(instruments.map(|(index, slot)| (format!("instruments.{index}."), hash(slot.kind))))
        .collect()
    }
}

/// The colour of the menu section that owns an Aux click action.
pub(super) fn action_home_color(action: &NativeMenuAction) -> u16 {
    match action {
        NativeMenuAction::BehaviorAction(_)
        | NativeMenuAction::LayerBehaviorAction { .. }
        | NativeMenuAction::ResetBehavior
        | NativeMenuAction::ResetLayerBehavior { .. } => section_color(BUILD_LABEL),
        NativeMenuAction::PlatformEffect(action) => section_color(action.home_section()),
        _ => key_home_section_color(""),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native_menu::section_labels::{LINK_LABEL, PLAY_LABEL};
    use crate::native_menu::PlatformAction;
    use crate::native_runner::NativeRunnerConfig;
    use platform_core::palette;

    fn runner() -> NativeRunner {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        runner.skip_startup_splash();
        runner.fx_buses[0].slots[0].fx_type = "delay".into();
        runner.fx_buses[0].slots[0].params = serde_json::json!({ "timeMs": 250, "feedback": 0.35 });
        runner.rebuild_menu();
        runner
    }

    #[test]
    fn hints_asked_for_while_the_board_still_loads_name_every_turn_once_the_menu_is_built() {
        let payload: serde_json::Value = crate::pi_default_config();
        let mut runner =
            NativeRunner::new_with_unbuilt_menu(NativeRunnerConfig::default()).unwrap();
        runner.apply_config_payload(payload).unwrap();
        let _ = runner.aux_hints();
        runner.finish_startup_load();
        runner.skip_startup_splash();

        let hints = runner.aux_hints();
        let turn = |index: usize| {
            hints.normal[index]
                .turn
                .as_ref()
                .map(|turn| turn.text.as_str())
        };
        assert_eq!(turn(0), Some("I1 Cutoff"));
        assert_eq!(turn(1), Some("B3 Mix"));
        assert_eq!(turn(2), Some("L5 Density"));
        assert_eq!(
            hints.normal[2]
                .click
                .as_ref()
                .map(|click| click.text.as_str()),
            Some("L5 Reseed Stars")
        );
    }

    #[test]
    fn auto_hints_follow_the_focused_page_and_target_home() {
        let mut runner = runner();
        assert!(runner
            .menu
            .focus_item_key("mixer.buses.0.slot1.delay.feedback"));
        let hints = runner.aux_hints();
        let turn = |index: usize| hints.normal[index].turn.as_ref().unwrap();
        assert_eq!(turn(0).text, "B1 Mix");
        assert_eq!(turn(1).text, "B1 FB");
        assert_eq!(turn(2).text, "B1 Time");
        assert!(hints.normal.iter().all(|hint| hint.click.is_none()));
        assert_eq!(turn(0).color, palette::BLUE_RGB565);
        assert_eq!(turn(0).source, OledHintSource::Auto);
        assert_eq!(hints.shift[0].turn.as_ref().unwrap().text, "B1 Spread");

        runner.display.ui.aux_auto_hints = false;
        assert_eq!(runner.aux_hints(), OledAuxHints::default());
    }

    #[test]
    fn manual_hints_win_their_slot_and_follow_their_toggle() {
        let mut runner = runner();
        assert!(runner
            .menu
            .focus_item_key("mixer.buses.0.slot1.delay.feedback"));
        runner.aux_bindings[2] = Some(NativeAuxBinding {
            turn_key: Some("transport.bpm".into()),
            press_action: Some(NativeMenuAction::PlatformEffect(PlatformAction::PlayFxMap)),
        });
        let hints = runner.aux_hints();
        let manual = &hints.normal[2];
        let turn = manual.turn.as_ref().unwrap();
        assert_eq!(turn.source, OledHintSource::Manual);
        assert_eq!(turn.color, section_color(LINK_LABEL));
        assert_eq!(turn.text, "BPM");
        let click = manual.click.as_ref().unwrap();
        assert_eq!(click.text, "Assign FX");
        assert_eq!(click.color, section_color(PLAY_LABEL));

        runner.display.ui.aux_manual_hints = false;
        let hints = runner.aux_hints();
        assert!(hints.normal[2].turn.is_none());
        assert!(hints.normal[2].click.is_none());
        assert_eq!(hints.normal[0].turn.as_ref().unwrap().text, "B1 Mix");

        runner.display.ui.aux_manual_hints = true;
        runner.aux_bindings[2] = None;
        let hints = runner.aux_hints();
        assert_eq!(hints.normal[2].turn.as_ref().unwrap().text, "B1 Time");
    }

    #[test]
    fn a_manual_hint_whose_target_left_with_its_fx_type_shows_nothing() {
        let mut runner = runner();
        runner.aux_bindings[1] = Some(NativeAuxBinding {
            turn_key: Some("mixer.buses.0.slot1.delay.spreadPct".into()),
            press_action: None,
        });
        assert!(runner
            .menu
            .focus_item_key("mixer.buses.0.slot1.delay.feedback"));
        assert_eq!(
            runner.aux_hints().normal[1].turn.as_ref().unwrap().text,
            "B1 Spread"
        );

        runner.edit_menu_key("mixer.buses.0.slot1.type", 1).unwrap();
        assert_ne!(runner.fx_buses[0].slots[0].fx_type, "delay");
        assert!(runner
            .menu
            .binding_spec_for_key("mixer.buses.0.slot1.delay.spreadPct")
            .is_none());
        assert!(runner.aux_hints().normal[1].turn.is_none());
    }

    #[test]
    fn life_shift_hint_names_the_glider_interval_by_its_distinguishing_word() {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        runner.skip_startup_splash();
        assert_eq!(runner.active_behavior().id(), "life");
        assert!(runner
            .menu
            .focus_item_key("layers.0.build.life.randomCellsPerTick"));
        let hints = runner.aux_hints();
        let shift = &hints.shift[0];
        assert_eq!(shift.turn.as_ref().unwrap().text, "L1 Interval");
        assert_eq!(shift.click.as_ref().unwrap().text, "Glider");
        assert_eq!(hints.normal[1].turn.as_ref().unwrap().text, "L1 Count");
    }
}
