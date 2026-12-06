use super::super::aux_auto_map::{AuxBindingSource, ResolvedAuxSlot};
use super::super::toast::text::bank_head;
use super::super::*;
use crate::native_menu::section_labels::{BUILD_LABEL, PLAY_LABEL};
use crate::native_menu::PlatformAction;
use crate::oled_frame::body_text_fits;

impl NativeRunner {
    pub(in crate::native_runner) fn aux_mapping_popup(&self) -> NativeHelpPopup {
        let normal_slots = self.overlay_aux_slots();
        let shifted_slots = (0..platform_core::AUX_ENCODER_COUNT)
            .map(|index| self.effective_shift_aux_slot(index))
            .collect::<Vec<_>>();
        let mut lines = Vec::new();
        let context = format!("Auto: {}", self.aux_overlay_context_label());
        if body_text_fits(&context) {
            lines.push(context);
        }
        self.append_aux_mapping_lines(&mut lines, &normal_slots, false);
        self.append_aux_mapping_lines(&mut lines, &shifted_slots, true);
        NativeHelpPopup {
            title: overlay_title().into(),
            lines,
            scroll: 0,
        }
    }

    fn aux_overlay_context_label(&self) -> String {
        let (selected_key, selected_action) = self.menu.current_binding_target();
        let path = self.menu.current_focus_path();
        if let Some(key) = selected_key {
            if let Some(label) = aux_overlay_key_context_label(&key) {
                return label.into();
            }
        }
        if matches!(
            selected_action,
            Some(NativeMenuAction::PlatformEffect(
                PlatformAction::SampleAssign { .. }
            ))
        ) {
            return "Sample".into();
        }
        if path.contains(BUILD_LABEL) {
            return BUILD_LABEL.into();
        }
        if path.contains(PLAY_LABEL) {
            return "Play FX".into();
        }
        "Aux Map".into()
    }

    fn overlay_aux_slots(&self) -> Vec<ResolvedAuxSlot> {
        (0..platform_core::AUX_ENCODER_COUNT)
            .map(|index| self.effective_aux_slot(index))
            .collect()
    }

    /// Each Aux control's turn and click: the control on one line, and below it the target as
    /// its use toast names it, a turn with its current value.
    fn append_aux_mapping_lines(
        &self,
        lines: &mut Vec<String>,
        slots: &[ResolvedAuxSlot],
        shifted: bool,
    ) {
        for (index, slot) in slots.iter().enumerate() {
            let turn = slot.turn.as_ref().map(|turn| {
                let target = Self::aux_turn_label_with_target(turn);
                match self.aux_gauge(&turn.key) {
                    Some(gauge) => format!("{target}: {}", gauge.value),
                    None => target,
                }
            });
            let press = slot
                .press
                .as_ref()
                .map(|press| self.aux_press_label_with_target(press));
            for (control, target, source) in [
                ("Trn", turn, slot.turn_source),
                ("Clk", press, slot.press_source),
            ] {
                let head = bank_head(shifted, &format!("{control}-{}", index + 1));
                append_aux_binding_lines(lines, &head, target.as_deref(), source);
            }
        }
    }
}

fn append_aux_binding_lines(
    lines: &mut Vec<String>,
    head: &str,
    target: Option<&str>,
    source: AuxBindingSource,
) {
    let (Some(target), Some(source)) = (
        target,
        match source {
            AuxBindingSource::Auto => Some("auto"),
            AuxBindingSource::Custom => Some("man"),
            AuxBindingSource::None => None,
        },
    ) else {
        lines.push(format!("{head} -"));
        return;
    };
    lines.push(format!("{head} {source}"));
    let mut row = String::new();
    for word in target.split_whitespace() {
        let joined = if row.is_empty() {
            word.to_string()
        } else {
            format!("{row} {word}")
        };
        if row.is_empty() || body_text_fits(&joined) {
            row = joined;
        } else {
            lines.push(row);
            row = word.to_string();
        }
    }
    lines.push(row);
}

fn overlay_title() -> &'static str {
    "AUX MAP"
}

fn aux_overlay_key_context_label(key: &str) -> Option<&'static str> {
    aux_overlay_filter_context(key)
        .or_else(|| aux_overlay_env_context(key))
        .or_else(|| aux_overlay_oscillator_context(key))
        .or_else(|| aux_overlay_fx_context(key))
        .or_else(|| aux_overlay_behavior_context(key))
}

fn aux_overlay_filter_context(key: &str) -> Option<&'static str> {
    if key.contains(".synth.filter.") {
        Some("Synth Filter")
    } else if key.contains(".sample.filter.") {
        Some("Sample Filter")
    } else {
        None
    }
}

fn aux_overlay_env_context(key: &str) -> Option<&'static str> {
    if key.contains(".synth.ampEnv.") || key.contains(".sample.ampEnv.") {
        Some("Amp Env")
    } else if key.contains(".synth.filterEnv.") || key.contains(".sample.filterEnv.") {
        Some("Filter Env")
    } else {
        None
    }
}

fn aux_overlay_oscillator_context(key: &str) -> Option<&'static str> {
    if key.contains(".synth.osc1.") {
        Some("Osc 1")
    } else if key.contains(".synth.osc2.") {
        Some("Osc 2")
    } else {
        None
    }
}

fn aux_overlay_fx_context(key: &str) -> Option<&'static str> {
    if key.contains("mixer.buses.") {
        Some("FX Bus")
    } else if key.contains("mixer.master.slots.") {
        Some("Global FX")
    } else if key.contains("play.fx.params.") {
        Some("Play FX")
    } else {
        None
    }
}

fn aux_overlay_behavior_context(key: &str) -> Option<&'static str> {
    if key.starts_with("layers.") && key.contains(".behaviorConfig.") {
        Some(BUILD_LABEL)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native_runner::aux_auto_map::{ResolvedAuxPress, ResolvedAuxTurn};

    fn slot(
        turn_label: Option<&str>,
        turn_source: AuxBindingSource,
        press_label: Option<&str>,
        press_source: AuxBindingSource,
    ) -> ResolvedAuxSlot {
        ResolvedAuxSlot {
            turn: turn_label.map(|label| ResolvedAuxTurn {
                key: String::new(),
                label: label.into(),
            }),
            press: press_label.map(|label| ResolvedAuxPress {
                action: NativeMenuAction::NavigateBack,
                label: label.into(),
            }),
            turn_source,
            press_source,
        }
    }

    fn mapping_lines(slots: &[ResolvedAuxSlot], shifted: bool) -> Vec<String> {
        let runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        let mut lines = Vec::new();
        runner.append_aux_mapping_lines(&mut lines, slots, shifted);
        lines
    }

    #[test]
    fn aux_mapping_rows_name_each_control_then_its_target() {
        let slots = vec![
            slot(
                Some("Cutoff"),
                AuxBindingSource::Auto,
                None,
                AuxBindingSource::None,
            ),
            slot(
                Some("Resonance"),
                AuxBindingSource::Custom,
                Some("Panic"),
                AuxBindingSource::Custom,
            ),
            slot(None, AuxBindingSource::None, None, AuxBindingSource::None),
        ];
        let mut lines = mapping_lines(&slots, false);
        lines.extend(mapping_lines(&slots, true));

        assert_eq!(
            lines,
            [
                "Trn-1 auto",
                "Cutoff",
                "Clk-1 -",
                "Trn-2 man",
                "Resonance",
                "Clk-2 man",
                "Panic",
                "Trn-3 -",
                "Clk-3 -",
                "S+Trn-1 auto",
                "Cutoff",
                "S+Clk-1 -",
                "S+Trn-2 man",
                "Resonance",
                "S+Clk-2 man",
                "Panic",
                "S+Trn-3 -",
                "S+Clk-3 -",
            ]
        );
    }

    #[test]
    fn a_long_aux_mapping_target_wraps_below_its_control() {
        let label = "Long MIDI Panic Mapping Label";
        let slots = [slot(
            Some(label),
            AuxBindingSource::Custom,
            None,
            AuxBindingSource::None,
        )];
        let lines = mapping_lines(&slots, false);

        assert_eq!(lines[0], "Trn-1 man");
        let wrapped = &lines[1..lines.len() - 1];
        assert!(wrapped.len() > 1);
        assert!(wrapped.iter().all(|line| body_text_fits(line)));
        assert_eq!(wrapped.join(" "), label);
        assert_eq!(lines.last().unwrap(), "Clk-1 -");
    }
}
