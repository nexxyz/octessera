use super::format::{
    format_item_bar_value, format_item_full_selected_line, format_item_row, section_color_for_label,
};
use super::{
    NativeMenuItem, NativeMenuModel, NativeMenuPick, NativeMenuRowKind, NativeMenuScrollMetadata,
    NativeMenuSnapshot, NativeMenuValue,
};
use std::ops::Range;

const MENU_BODY_ROWS: usize = 8;

impl NativeMenuModel {
    pub fn snapshot(&self) -> NativeMenuSnapshot {
        let siblings = self.current_siblings();
        if siblings.is_empty() {
            return empty_snapshot(self.path_label(), self.path_section_color());
        }
        let cursor = self.state.cursor.min(siblings.len() - 1);
        let (mut snapshot, start, total_rows) = match self.shown_rows() {
            Some(shown) => {
                let (cursor, total_rows) = self.cursor_among(shown.clone());
                let window = snapshot_window(cursor, total_rows);
                let rows = shown.skip(window.start).take(window.len());
                let rows = rows.map(|i| (i, &siblings[i]));
                (self.rows_snapshot(rows), window.start, total_rows)
            }
            None => {
                let window = snapshot_window(cursor, siblings.len());
                let rows = window.clone().map(|i| (i, &siblings[i]));
                (self.rows_snapshot(rows), window.start, siblings.len())
            }
        };
        if let Some(scroll) = snapshot.scroll.as_mut() {
            scroll.scroll_offset = start;
            scroll.total_rows = total_rows;
        }
        snapshot
    }

    /// The same rows `snapshot` produces for the selected item, without the
    /// surrounding window; for checks that only look at the selected row.
    pub fn selected_item_snapshot(&self) -> NativeMenuSnapshot {
        let siblings = self.current_siblings();
        if siblings.is_empty() {
            return empty_snapshot(self.path_label(), self.path_section_color());
        }
        let cursor = self.state.cursor.min(siblings.len() - 1);
        self.rows_snapshot(std::iter::once((cursor, &siblings[cursor])))
    }

    fn rows_snapshot<'a>(
        &self,
        items: impl Iterator<Item = (usize, &'a NativeMenuItem)>,
    ) -> NativeMenuSnapshot {
        let path = self.path_label();
        let section_color = self.path_section_color();
        let root_level = self.state.stack.is_empty();
        let rows = items.size_hint().1.unwrap_or(MENU_BODY_ROWS);
        let pick_list = self.open_pick_list();
        let mut snapshot = NativeMenuSnapshot {
            path,
            section_color,
            lines: Vec::with_capacity(rows),
            colors: Vec::with_capacity(rows),
            bar_values: Vec::with_capacity(rows),
            scroll: None,
            line_keys: Vec::with_capacity(rows),
            line_actions: Vec::with_capacity(rows),
            full_lines: Vec::with_capacity(rows),
            rows: Vec::with_capacity(rows),
            selected_row: None,
            selected_action: None,
            list: pick_list != NativeMenuPick::None,
        };
        for (index, item) in items {
            push_item_row(self, item, index, root_level, section_color, &mut snapshot);
            if pick_list == NativeMenuPick::Value {
                mark_picker_entry(item, &mut snapshot);
            }
        }
        if snapshot.lines.is_empty() {
            return NativeMenuSnapshot {
                list: snapshot.list,
                ..empty_snapshot(snapshot.path, section_color)
            };
        }
        let visible_rows = snapshot.lines.len();
        snapshot.scroll = Some(NativeMenuScrollMetadata {
            scroll_offset: 0,
            total_rows: visible_rows,
            visible_rows,
        });
        snapshot.selected_action = selected_action(self.current_item());
        snapshot
    }
}

fn empty_snapshot(path: String, section_color: u16) -> NativeMenuSnapshot {
    NativeMenuSnapshot {
        path,
        section_color,
        lines: vec!["(empty)".into()],
        colors: vec![section_color],
        bar_values: vec![None],
        scroll: Some(NativeMenuScrollMetadata {
            scroll_offset: 0,
            total_rows: 1,
            visible_rows: 1,
        }),
        line_keys: vec![None],
        line_actions: vec![None],
        full_lines: vec![None],
        rows: vec![None],
        selected_row: Some(0),
        selected_action: None,
        list: false,
    }
}

/// The window of rows drawn around the row at `cursor` of `total_rows`.
fn snapshot_window(cursor: usize, total_rows: usize) -> Range<usize> {
    let start = cursor.saturating_sub((MENU_BODY_ROWS - 1) / 2);
    let end = (start + MENU_BODY_ROWS).min(total_rows);
    end.saturating_sub(MENU_BODY_ROWS)..end
}

fn push_item_row(
    model: &NativeMenuModel,
    item: &NativeMenuItem,
    index: usize,
    root_level: bool,
    section_color: u16,
    snapshot: &mut NativeMenuSnapshot,
) {
    let selected = index == model.state.cursor;
    let editing = selected && model.state.editing;
    if selected {
        snapshot.selected_row = Some(snapshot.lines.len());
    }
    let (mut line, mut row) = format_item_row(item, selected, editing);
    let incoming = model
        .incoming_bpm
        .filter(|_| item.key.as_deref() == Some("transport.bpm"))
        .map(|bpm| format!(" ({bpm})"));
    if let Some(incoming) = &incoming {
        line.push_str(incoming);
        if let Some(row) = &mut row {
            row.value.push_str(incoming);
        }
    }
    snapshot.lines.push(line);
    snapshot.rows.push(row);
    let color = item_section_color(root_level, section_color, &item.label);
    snapshot.colors.push(if is_inert_row(item) {
        dim_rgb565(color)
    } else {
        color
    });
    snapshot.line_keys.push(item.key.clone());
    snapshot.line_actions.push(selected_action(item));
    snapshot.full_lines.push(
        (selected && (!editing || super::format::is_link_instrument_target(item)))
            .then(|| format_item_full_selected_line(item))
            .flatten()
            .map(|full| full + incoming.as_deref().unwrap_or("")),
    );
    snapshot.bar_values.push(match incoming {
        Some(_) => None,
        None => format_item_bar_value(item, &model.numeric_display_mode),
    });
}

/// Pressing an entry of a value picker's list picks it, so its action row has no `!`; the
/// `Current:` shortcut row keeps it.
fn mark_picker_entry(item: &NativeMenuItem, snapshot: &mut NativeMenuSnapshot) {
    let shortcut = item
        .key
        .as_deref()
        .is_some_and(|key| key.ends_with(".current"));
    if let Some(Some(row)) = snapshot.rows.last_mut() {
        if row.kind == NativeMenuRowKind::Action && !shortcut {
            row.kind = NativeMenuRowKind::Entry;
        }
    }
}

/// A labelled row with nothing to open, edit or press, such as `Searching...`.
fn is_inert_row(item: &NativeMenuItem) -> bool {
    !item.label.is_empty()
        && item.key.is_none()
        && item.children.is_empty()
        && item.value == NativeMenuValue::Group
}

/// Half brightness: each RGB565 channel shifted right by one.
fn dim_rgb565(color: u16) -> u16 {
    (color >> 1) & 0x7BEF
}

fn item_section_color(root_level: bool, section_color: u16, label: &str) -> u16 {
    if root_level {
        section_color_for_label(label)
    } else {
        section_color
    }
}

fn selected_action(item: &NativeMenuItem) -> Option<super::NativeMenuAction> {
    match &item.value {
        NativeMenuValue::Action(action) => Some(action.clone()),
        _ => None,
    }
}
