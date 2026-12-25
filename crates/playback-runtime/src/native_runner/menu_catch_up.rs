//! The menu rows a source's value changes catch up outside the step. While the runner plays (a
//! pulse, a clock byte, a CC or a note in, a glide of the XY pad, a press of a layer's tile) the
//! menu waits: a changed value and the rows a flipped mode shows or hides are only noted here,
//! and the menu takes them before it is next drawn or takes input. Elsewhere it takes each
//! change at once.

use super::play_pages::ActivePlayMode;
use super::{NativeRunner, Value};
use crate::protocol::HostMessage;

/// Rows to show again from the settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StaleRows {
    BusName(usize),
    /// A bus slot's rows; with `type_changed`, its title and the binding pickers too.
    BusSlot {
        bus: usize,
        slot: usize,
        type_changed: bool,
    },
    MasterSlot(usize),
    PlayFx,
    NoteMapping(usize),
    Arp(usize),
    Scanning(usize),
    Lanes(usize),
    DelayStampLabels(usize),
    Instrument(usize, InstrumentRows),
}

/// How much of an instrument to show again, each with what the ones before it show.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum InstrumentRows {
    Label,
    All,
    /// All, a focus on the old Sample Slot's row moving to the new one's.
    SampleSlot,
    /// All, and the name and type wherever else they show.
    Identity,
}

impl StaleRows {
    /// The rows that cover both this and `other`; `None` when they are different places.
    fn merged(self, other: Self) -> Option<Self> {
        match (self, other) {
            (Self::Instrument(index, rows), Self::Instrument(other, more)) if index == other => {
                Some(Self::Instrument(index, rows.max(more)))
            }
            (
                Self::BusSlot {
                    bus,
                    slot,
                    type_changed,
                },
                Self::BusSlot {
                    bus: other_bus,
                    slot: other_slot,
                    type_changed: other_changed,
                },
            ) if (bus, slot) == (other_bus, other_slot) => Some(Self::BusSlot {
                bus,
                slot,
                type_changed: type_changed || other_changed,
            }),
            _ => (self == other).then_some(self),
        }
    }
}

#[derive(Clone, Debug)]
pub(super) enum MenuChange {
    Value(String, Value),
    Rows(StaleRows),
}

/// The changes the menu waits to take, in order. A place named again moves to the end, so rows
/// shown from the settings never bring back an older value and a later value stands on them.
#[derive(Clone, Debug, Default)]
pub(super) struct WaitingMenu {
    pub(super) waits: bool,
    changes: Vec<MenuChange>,
}

impl WaitingMenu {
    fn note_value(&mut self, key: &str, value: &Value) {
        let noted = self
            .changes
            .iter()
            .position(|change| matches!(change, MenuChange::Value(noted, _) if noted == key));
        let key = match noted.map(|index| self.changes.remove(index)) {
            Some(MenuChange::Value(key, _)) => key,
            _ => key.to_owned(),
        };
        self.changes.push(MenuChange::Value(key, value.clone()));
    }

    fn note_rows(&mut self, mut rows: StaleRows) {
        self.changes.retain(|change| {
            let merged = match change {
                MenuChange::Rows(noted) => noted.merged(rows),
                MenuChange::Value(..) => None,
            };
            rows = merged.unwrap_or(rows);
            merged.is_none()
        });
        self.changes.push(MenuChange::Rows(rows));
    }

    pub(super) fn is_behind(&self) -> bool {
        !self.changes.is_empty()
    }

    /// Forgets the changes: a rebuilt menu shows them all.
    pub(super) fn clear(&mut self) {
        self.changes.clear();
    }
}

impl NativeRunner {
    /// Runs `play` with the menu waiting.
    pub(super) fn play_past_the_menu<T>(&mut self, play: impl FnOnce(&mut Self) -> T) -> T {
        #[cfg(test)]
        self.menu.root.closed.set(true);
        let result = self.with_flag(|pending| &mut pending.menu.waits, play);
        #[cfg(test)]
        self.menu.root.closed.set(self.pending.menu.is_behind());
        result
    }

    /// Shows `value` on the row with `key`, if the menu has one.
    pub(super) fn show_value(&mut self, key: &str, value: &Value) {
        if self.pending.menu.waits {
            self.pending.menu.note_value(key, value);
        } else {
            self.catch_up_menu();
            self.set_row_value(key, value);
        }
    }

    pub(super) fn show_rows(&mut self, rows: StaleRows) {
        if self.pending.menu.waits {
            self.pending.menu.note_rows(rows);
        } else {
            self.catch_up_menu();
            self.show_rows_now(rows);
        }
    }

    /// Brings the menu up to date before it is drawn or read; it waits no longer in this message.
    pub(super) fn catch_up_menu(&mut self) {
        self.pending.menu.waits = false;
        #[cfg(test)]
        self.menu.root.closed.set(false);
        if !self.pending.menu.is_behind() {
            return;
        }
        for change in std::mem::take(&mut self.pending.menu.changes) {
            match change {
                MenuChange::Value(key, value) => self.set_row_value(&key, &value),
                MenuChange::Rows(rows) => self.show_rows_now(rows),
            }
        }
    }

    /// Whether `message` only plays, leaving the menu alone until something draws or edits it.
    pub(super) fn plays_past_the_menu(&self, message: &HostMessage) -> bool {
        match message {
            HostMessage::TransportPulseStep { .. }
            | HostMessage::MidiRealtimeStart
            | HostMessage::MidiRealtimeContinue
            | HostMessage::MidiRealtimeStop
            | HostMessage::TransportStop
            | HostMessage::MidiRealtimeClock { .. }
            | HostMessage::MidiNote { .. } => true,
            HostMessage::MidiControlChange { .. } => self.midi_cc_learn.is_none(),
            HostMessage::DeviceInput { input, .. } => {
                let ui = &self.display.ui;
                matches!(
                    input.get("type").and_then(Value::as_str),
                    Some("grid_press" | "grid_release")
                ) && self.active_play_mode == ActivePlayMode::None
                    && self.grid_assign.is_none()
                    && !(ui.fn_held || ui.shift_held || ui.combined_modifier_held)
                    && !self.menu.state.editing
            }
            HostMessage::PresentedRuntimeErrorInput { .. } | HostMessage::RuntimeResult { .. } => {
                false
            }
        }
    }

    fn set_row_value(&mut self, key: &str, value: &Value) {
        match value {
            Value::Number(number) => {
                if let Some(number) = number.as_f64() {
                    self.menu
                        .set_number_value_for_key(key, number.round() as i32);
                }
            }
            Value::String(option) => {
                self.menu.set_enum_value_for_key(key, option);
            }
            Value::Bool(on) => {
                self.menu.set_bool_value_for_key(key, *on);
            }
            _ => {}
        }
    }

    fn show_rows_now(&mut self, rows: StaleRows) {
        match rows {
            StaleRows::BusName(bus) => self.show_fx_bus_name(bus),
            StaleRows::BusSlot {
                bus,
                slot,
                type_changed: true,
            } => self.show_fx_bus_slot_type(bus, slot),
            StaleRows::BusSlot { bus, slot, .. } => self.show_fx_slot_param_rows(bus, slot),
            StaleRows::MasterSlot(slot) => self.show_global_fx_slot_type(slot),
            StaleRows::PlayFx => {
                self.with_menu_config(|menu, config| menu.show_play_fx_rows(config));
            }
            StaleRows::NoteMapping(layer) => {
                let link = &self.layers[layer].link;
                self.menu.show_note_mapping_rows(layer, link);
            }
            StaleRows::Arp(layer) => {
                let link = &self.layers[layer].link;
                self.menu.show_link_arp_rows(layer, &link.arp);
            }
            StaleRows::Scanning(layer) => {
                let link = &self.layers[layer].link;
                self.menu.show_link_scanning_rows(layer, link);
            }
            StaleRows::Lanes(layer) => {
                let link = &self.layers[layer].link;
                self.menu.show_link_axis_rows(layer, link);
            }
            StaleRows::DelayStampLabels(layer) => self.show_delay_stamp_values(layer),
            StaleRows::Instrument(index, InstrumentRows::Label) => {
                self.with_menu_config(|menu, config| menu.show_instrument_label(config, index));
            }
            StaleRows::Instrument(index, InstrumentRows::All) => {
                self.show_instrument_rows_keeping_cursor(index);
            }
            StaleRows::Instrument(index, InstrumentRows::SampleSlot) => {
                self.show_sampler_rows_for_slot(index);
            }
            StaleRows::Instrument(index, InstrumentRows::Identity) => {
                let open_path = self.menu.open_path_rows();
                self.show_instrument_identity_rows(index);
                self.menu.keep_open_path(&open_path);
            }
        }
    }
}
