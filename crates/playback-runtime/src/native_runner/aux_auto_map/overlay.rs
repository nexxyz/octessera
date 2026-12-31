use super::super::aux_auto_map::{AuxBindingSource, ResolvedAuxSlot};
use super::super::*;
use crate::native_menu::section_labels::{BUILD_LABEL, PLAY_LABEL};
use crate::native_menu::PlatformAction;
use crate::oled_frame::{gutter_text_fits, OledAuxCap};

impl NativeRunner {
    pub(in crate::native_runner) fn aux_mapping_popup(&self) -> NativeHelpPopup {
        let normal_slots = self.overlay_aux_slots();
        let shifted_slots = (0..platform_core::AUX_ENCODER_COUNT)
            .map(|index| self.effective_shift_aux_slot(index))
            .collect::<Vec<_>>();
        let mut lines = Vec::new();
        let mut caps = Vec::new();
        let context = format!("Auto: {}", self.aux_overlay_context_label());
        if gutter_text_fits(&context) {
            lines.push(context);
            caps.push(None);
        }
        self.append_aux_mapping_lines(&mut lines, &mut caps, &normal_slots, false);
        self.append_aux_mapping_lines(&mut lines, &mut caps, &shifted_slots, true);
        NativeHelpPopup {
            title: overlay_title().into(),
            lines,
            caps,
            scroll: 0,
        }
    }

    fn aux_overlay_context_label(&self) -> String {
        let (selected_key, selected_action) = self.menu.current_binding_target();
        let path = self.menu.current_focus_path();
        if let Some(key) = selected_key {
            if let Some(label) = aux_overlay_key_context_label(&key) {
                return label;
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

    /// Each Aux encoder's cap once, beside its turn line with its click line below: each
    /// control followed by its target as its use toast names it, a turn with its current value,
    /// a long target wrapping onto the next lines.
    fn append_aux_mapping_lines(
        &self,
        lines: &mut Vec<String>,
        caps: &mut Vec<Option<OledAuxCap>>,
        slots: &[ResolvedAuxSlot],
        shift: bool,
    ) {
        for (index, slot) in slots.iter().enumerate() {
            let turn = slot.turn.as_ref().map(|turn| {
                let target = self.aux_turn_target_label(turn);
                match self.aux_gauge(&turn.key) {
                    Some(gauge) => format!("{target}: {}", gauge.value),
                    None => target,
                }
            });
            let press = slot
                .press
                .as_ref()
                .map(|press| self.aux_press_label_with_target(press));
            let first = lines.len();
            for (control, target, source) in [
                ("Trn", turn, slot.turn_source),
                ("Clk", press, slot.press_source),
            ] {
                append_aux_binding_lines(lines, control, target.as_deref(), source);
            }
            caps.resize(lines.len(), None);
            caps[first] = Some(OledAuxCap {
                encoder: index as u8 + 1,
                shift,
            });
        }
    }
}

fn append_aux_binding_lines(
    lines: &mut Vec<String>,
    control: &str,
    target: Option<&str>,
    source: AuxBindingSource,
) {
    let target = target.filter(|_| source != AuxBindingSource::None);
    let Some(target) = target else {
        lines.push(format!("{control} -"));
        return;
    };
    let mut row = control.to_string();
    for word in target.split_whitespace() {
        let joined = format!("{row} {word}");
        if gutter_text_fits(&joined) {
            row = joined;
        } else {
            lines.push(std::mem::replace(&mut row, word.to_string()));
        }
    }
    lines.push(row);
}

fn overlay_title() -> &'static str {
    "AUX MAP"
}

fn aux_overlay_key_context_label(key: &str) -> Option<String> {
    aux_overlay_instrument_context(key)
        .or_else(|| aux_overlay_fx_context(key).map(Into::into))
        .or_else(|| aux_overlay_behavior_context(key).map(Into::into))
}

/// An instrument's envelope and oscillator pages by their own names, its filter page with the
/// type's name before it, and every other page of a type by the type's name alone.
fn aux_overlay_instrument_context(key: &str) -> Option<String> {
    let (_, field) = parse_instrument_binding_key(key)?;
    let (kind, field) = field.split_once('.')?;
    let kind = match kind {
        "synth" => "Synth",
        "fm" => "FM",
        "pluck" => "Pluck",
        "drum" => "Drum",
        "sample" => "Sample",
        _ => return None,
    };
    let page = field.split_once('.').map_or(field, |(page, _)| page);
    Some(match page {
        "filter" => format!("{kind} Filter"),
        "ampEnv" => "Amp Env".into(),
        "filterEnv" => "Filter Env".into(),
        "indexEnv" => "Index Env".into(),
        "osc1" => "Osc 1".into(),
        "osc2" => "Osc 2".into(),
        _ => kind.into(),
    })
}

fn aux_overlay_fx_context(key: &str) -> Option<&'static str> {
    if key.contains("mixer.buses.") {
        Some("FX Bus")
    } else if key.contains("mixer.master.slots.") {
        Some("Global FX")
    } else if crate::native_runner::play_fx::config::play_fx_param_key(key).is_some() {
        Some("Play FX")
    } else {
        None
    }
}

fn aux_overlay_behavior_context(key: &str) -> Option<&'static str> {
    if super::super::parse_behavior_setting_key(key).is_some() {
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

    fn mapping_lines(slots: &[ResolvedAuxSlot], shift: bool) -> Vec<(String, Option<OledAuxCap>)> {
        let runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        let (mut lines, mut caps) = (Vec::new(), Vec::new());
        runner.append_aux_mapping_lines(&mut lines, &mut caps, slots, shift);
        assert_eq!(lines.len(), caps.len());
        lines.into_iter().zip(caps).collect()
    }

    #[test]
    fn aux_mapping_rows_show_each_encoder_cap_once_beside_its_turn_and_its_click_targets() {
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
        let cap = |encoder, shift| Some(OledAuxCap { encoder, shift });
        for shift in [false, true] {
            let lines = mapping_lines(&slots, shift);
            let expected = [
                ("Trn Cutoff", cap(1, shift)),
                ("Clk -", None),
                ("Trn Resonance", cap(2, shift)),
                ("Clk Panic", None),
                ("Trn -", cap(3, shift)),
                ("Clk -", None),
            ]
            .map(|(line, cap)| (line.to_string(), cap));
            assert_eq!(lines, expected, "shift {shift}");
        }
    }

    #[test]
    fn a_long_aux_mapping_target_wraps_onto_lines_before_the_click() {
        let label = "Long MIDI Panic Mapping Label Beside The Cap";
        let slots = [slot(
            Some(label),
            AuxBindingSource::Custom,
            None,
            AuxBindingSource::None,
        )];
        let lines = mapping_lines(&slots, false)
            .into_iter()
            .map(|(line, _)| line)
            .collect::<Vec<_>>();

        let wrapped = &lines[..lines.len() - 1];
        assert!(wrapped.len() > 1);
        assert!(wrapped.iter().all(|line| gutter_text_fits(line)));
        assert_eq!(wrapped.join(" "), format!("Trn {label}"));
        assert_eq!(lines.last().unwrap(), "Clk -");
    }
}
