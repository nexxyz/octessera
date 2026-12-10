//! A load whose saved behavior fields could not all be read still loads, each such field at its
//! default. Auto Save then turns off, so the file stays as it was until the player saves.
use super::behavior_menu::behavior_display_label;
use super::{NativeHelpPopup, NativeRunner};
use crate::oled_frame::{wrap_text, MENU_BODY_RECT};

pub(super) const LENIENT_LOAD_TITLE: &str = "Loaded leniently";
const LENIENT_LOAD_INTRO: &str =
    "Some saved settings couldn't be read, so they took their defaults:";
const LENIENT_LOAD_OUTRO: &str =
    "Auto Save is off now, so the file stays as it was. Save to write over those settings, or turn Auto Save on again in System > Saves.";

impl NativeRunner {
    /// After a load: when it left any saved behavior field at its default, turns Auto Save off,
    /// saves that System change, and names each such field in a popup.
    pub(super) fn present_lenient_load(&mut self) {
        let fields = std::mem::take(&mut self.pending.lenient_load_fields);
        if fields.is_empty() {
            return;
        }
        if self.auto_save_default {
            self.auto_save_default = false;
            self.forget_shown_save_failure(&crate::RuntimeOperation::StoreSaveDefault);
            self.menu.set_bool_value_for_key("autoSaveDefault", false);
            self.mark_system_dirty();
            self.save_system_change();
        }
        let columns = MENU_BODY_RECT.columns();
        let mut lines = wrap_text(LENIENT_LOAD_INTRO, columns);
        for (layer_index, field) in &fields {
            lines.extend(wrap_text(
                &self.lenient_field_name(*layer_index, field),
                columns,
            ));
        }
        lines.extend(wrap_text(LENIENT_LOAD_OUTRO, columns));
        self.show_load_notice(NativeHelpPopup {
            title: LENIENT_LOAD_TITLE.into(),
            lines,
            caps: Vec::new(),
            scroll: 0,
        });
    }

    /// `L1 life: Step`: the layer, its behavior, and the field's settings row or, for a
    /// field no row shows, its saved name.
    fn lenient_field_name(&self, layer_index: usize, field: &str) -> String {
        let engine = &self.layers[layer_index].engine;
        let behavior = engine.behavior();
        let label = behavior
            .config_menu(engine.state())
            .ok()
            .flatten()
            .unwrap_or_default()
            .into_iter()
            .find(|item| item.key == field)
            .map_or_else(|| field.to_string(), |item| item.label);
        format!(
            "L{} {}: {label}",
            layer_index + 1,
            behavior_display_label(behavior.id())
        )
    }
}

#[cfg(test)]
mod tests;
