use super::lenient_load::LENIENT_LOAD_TITLE;
use super::sample_browser::sample_availability::instruments_of;
use super::sample_paths::same_sample_path;
use super::{NativeHelpPopup, NativeRunner, NativeSampleAvailability};
use crate::oled_frame::{wrap_text, MENU_BODY_RECT};

const MISSING_SAMPLES_TITLE: &str = "Samples missing";
const MISSING_SAMPLES_INTRO: &str =
    "Missing, damaged or too long, so these slots stay silent. Pick a replacement sample:";
const SD_CARD_REPAIRED_TITLE: &str = "SD card repaired";
const SD_CARD_REPAIRED_TEXT: &str =
    "It was pulled or cut off mid-write, so a quick check tidied it up. A file written right then may be missing.";

impl NativeRunner {
    pub(super) fn apply_missing_samples(
        &mut self,
        only_instrument: Option<usize>,
        paths: &[String],
    ) {
        let newly_missing = self.sample_slots_where(|instrument_slot, path, availability| {
            only_instrument.is_none_or(|only| only == instrument_slot)
                && availability != NativeSampleAvailability::Unavailable
                && paths.iter().any(|missing| same_sample_path(missing, path))
        });
        if newly_missing.is_empty() {
            return;
        }
        let columns = MENU_BODY_RECT.columns();
        let mut lines = wrap_text(MISSING_SAMPLES_INTRO, columns);
        let mut listed = Vec::<&str>::new();
        for (instrument_slot, sample_slot) in &newly_missing {
            let Some(path) = self.current_sample_path(*instrument_slot, *sample_slot) else {
                continue;
            };
            if !listed.iter().any(|seen| same_sample_path(seen, path)) {
                listed.push(path);
                lines.extend(wrap_text(
                    &format!("I{} {path}", instrument_slot + 1),
                    columns,
                ));
            }
        }
        let changed_instruments =
            self.mark_sample_slots(&newly_missing, NativeSampleAvailability::Unavailable);
        if let Some(notice) = self.display.help_popup.take_if(|popup| {
            [SD_CARD_REPAIRED_TITLE, LENIENT_LOAD_TITLE].contains(&popup.title.as_str())
        }) {
            self.display.queued_notices.push(notice);
        }
        self.display.aux_mapping_peek_visible = false;
        self.display.help_popup = Some(NativeHelpPopup {
            title: MISSING_SAMPLES_TITLE.into(),
            lines,
            caps: Vec::new(),
            scroll: 0,
        });
        self.show_instruments_rows(&changed_instruments);
    }

    pub(super) fn show_sd_card_repaired(&mut self) {
        self.show_load_notice(NativeHelpPopup {
            title: SD_CARD_REPAIRED_TITLE.into(),
            lines: wrap_text(SD_CARD_REPAIRED_TEXT, MENU_BODY_RECT.columns()),
            caps: Vec::new(),
            scroll: 0,
        });
    }

    /// Shows a load notice, or queues it behind the missing-samples popup, which outranks it
    /// since it names slots to fix.
    pub(super) fn show_load_notice(&mut self, notice: NativeHelpPopup) {
        self.display
            .queued_notices
            .retain(|queued| queued.title != notice.title);
        if self
            .display
            .help_popup
            .as_ref()
            .is_some_and(|popup| popup.title == MISSING_SAMPLES_TITLE)
        {
            self.display.queued_notices.push(notice);
            return;
        }
        self.display.aux_mapping_peek_visible = false;
        self.display.help_popup = Some(notice);
    }

    /// A card arrived in SD2: instruments with a card sample that has not loaded load again
    /// through their normal audio load. Slots already playing keep their decoded sample.
    pub(super) fn reload_sd_card_samples(&mut self) {
        let unloaded = self.sample_slots_where(|_, path, availability| {
            availability == NativeSampleAvailability::Unavailable && is_sd_card_sample_path(path)
        });
        for instrument_slot in instruments_of(&unloaded) {
            self.queue_instrument_slot_config(instrument_slot);
        }
    }

    pub(super) fn apply_loaded_samples(&mut self, only_instrument: usize, paths: &[String]) {
        let loaded = self.sample_slots_where(|instrument_slot, path, availability| {
            instrument_slot == only_instrument
                && availability == NativeSampleAvailability::Unavailable
                && paths.iter().any(|loaded| same_sample_path(loaded, path))
        });
        if loaded.is_empty() {
            return;
        }
        let changed_instruments =
            self.mark_sample_slots(&loaded, NativeSampleAvailability::Available);
        self.close_missing_samples_once_none_left();
        self.show_instruments_rows(&changed_instruments);
    }

    /// Closes the `Samples missing` popup once no slot's sample is missing any more: when the
    /// samples load, or when a patch load leaves no slot playing one of them.
    pub(super) fn close_missing_samples_once_none_left(&mut self) {
        let nothing_missing = self
            .sample_availability
            .iter()
            .flatten()
            .all(|availability| *availability != NativeSampleAvailability::Unavailable);
        if nothing_missing
            && self
                .display
                .help_popup
                .as_ref()
                .is_some_and(|popup| popup.title == MISSING_SAMPLES_TITLE)
        {
            self.dismiss_help_popup();
        }
    }
}

fn is_sd_card_sample_path(path: &str) -> bool {
    let path = path.replace('\\', "/");
    path == "sd-card" || path.starts_with("sd-card/")
}

#[cfg(test)]
mod tests;
