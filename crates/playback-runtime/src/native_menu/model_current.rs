use super::format::{abbreviate_path, section_color_from_path};
use super::help::canonicalize_help_path;
use super::model_navigation_memory::navigation_memory_allowed;
use super::{NativeMenuItem, NativeMenuModel, NativeMenuPick, NativeMenuValue};

impl NativeMenuModel {
    pub(super) fn remember_current_group_cursor(&mut self) {
        let key = self.current_group_path();
        if navigation_memory_allowed(&key) {
            self.navigation_memory.insert(key, self.state.cursor);
        }
    }

    pub(super) fn path_label(&self) -> String {
        let labels = self.breadcrumb_labels();
        if labels.is_empty() {
            "Octessera".into()
        } else {
            abbreviate_path(&labels.join("/"))
        }
    }

    /// The breadcrumb of a screen `page` opens on top of the current page.
    pub(crate) fn breadcrumb_with_page(&self, page: &str) -> String {
        let mut labels = self.breadcrumb_labels();
        labels.push(page);
        abbreviate_path(&labels.join("/"))
    }

    fn breadcrumb_labels(&self) -> Vec<&str> {
        let mut node = &*self.root;
        let mut labels = Vec::with_capacity(self.state.stack.len() + 1);
        for idx in &self.state.stack {
            if let Some(next) = node.children.get(*idx) {
                labels.push(next.breadcrumb.as_deref().unwrap_or_else(|| {
                    match (next.pick, next.label.split_once(": ")) {
                        (NativeMenuPick::Value, Some((label, _))) => label,
                        _ => &next.label,
                    }
                }));
                node = next;
            }
        }
        labels
    }

    /// The pick of the list the open page belongs to, at any depth: `List`, `Value` or `None`.
    pub(super) fn open_pick_list(&self) -> NativeMenuPick {
        let mut node = &*self.root;
        for idx in &self.state.stack {
            let Some(next) = node.children.get(*idx) else {
                break;
            };
            if matches!(next.pick, NativeMenuPick::List | NativeMenuPick::Value) {
                return next.pick;
            }
            node = next;
        }
        NativeMenuPick::None
    }

    pub(super) fn path_section_color(&self) -> u16 {
        let labels = self.stack_labels();
        if labels.is_empty() {
            section_color_from_path("Octessera")
        } else {
            section_color_from_path(&labels.join("/"))
        }
    }

    pub(super) fn current_item_path(&self) -> String {
        let mut labels = self.stack_labels_with_menu();
        if self.current_siblings().is_empty() {
            return canonicalize_help_path(&labels.join(" > "));
        }
        labels.push(self.current_item().label.as_str());
        canonicalize_help_path(&labels.join(" > "))
    }

    pub(crate) fn current_group_path(&self) -> String {
        canonicalize_help_path(&self.stack_labels_with_menu().join(" > "))
    }

    pub(crate) fn current_siblings(&self) -> &Vec<NativeMenuItem> {
        &self.current_node().children
    }

    pub(super) fn current_item(&self) -> &NativeMenuItem {
        let siblings = self.current_siblings();
        &siblings[self.state.cursor.min(siblings.len().saturating_sub(1))]
    }

    pub(super) fn current_item_mut(&mut self) -> &mut NativeMenuItem {
        self.root.row_mut(&self.state.stack, self.state.cursor)
    }

    /// The key of the item whose children are the open page.
    pub(super) fn open_page_key(&self) -> Option<&str> {
        if self.state.stack.is_empty() {
            return None;
        }
        self.current_node().key.as_deref()
    }

    pub(super) fn current_node(&self) -> &NativeMenuItem {
        let mut node = &*self.root;
        for idx in &self.state.stack {
            if node.children.is_empty() {
                break;
            }
            node = &node.children[*idx.min(&node.children.len().saturating_sub(1))];
        }
        node
    }

    pub(crate) fn open_path_rows(&self) -> OpenPath {
        let mut node = &*self.root;
        let mut rows = Vec::with_capacity(self.state.stack.len() + 1);
        for index in self.state.stack.iter().chain([&self.state.cursor]) {
            let Some(next) = node
                .children
                .get((*index).min(node.children.len().saturating_sub(1)))
            else {
                break;
            };
            rows.push(row_identity(next).to_owned());
            node = next;
        }
        let text_cursor = match node.value {
            NativeMenuValue::Text { cursor, .. } => Some(cursor),
            _ => None,
        };
        OpenPath { rows, text_cursor }
    }

    /// After rows were replaced in place, keeps the cursor on its own row and open groups from
    /// `open_path_rows` before, wherever they sit now. A cursor whose row is gone stays at its
    /// place, on a neighbor, and stops editing. Whether the cursor's row was found.
    pub(crate) fn keep_open_path(&mut self, open_path: &OpenPath) -> bool {
        let found = self.reopen_path_rows(open_path);
        if !found {
            self.state.editing = false;
        }
        self.sync_open_picker();
        self.clamp_cursor_to_siblings();
        found
    }

    /// Finds the open path's rows again after rows came or went among their siblings. A cursor
    /// row that is gone keeps its place; an open group that is gone closes onto its place, unless
    /// that place holds the same group renamed, as `I1: Pluck` becoming `I1: FM`. A text row that
    /// stays keeps its text cursor. Whether the cursor's row was found.
    pub(super) fn reopen_path_rows(&mut self, open_path: &OpenPath) -> bool {
        let depth = self.state.stack.len();
        let mut node = &*self.root;
        for (level, row) in open_path.rows.iter().enumerate() {
            let at = self
                .state
                .stack
                .get(level)
                .copied()
                .unwrap_or(self.state.cursor);
            let find = |is_row: &dyn Fn(&NativeMenuItem) -> bool| {
                if node.children.get(at).is_some_and(is_row) {
                    Some(at)
                } else {
                    node.children.iter().position(is_row)
                }
            };
            let found = find(&|item| row_identity(item) == row)
                .or_else(|| find(&|item| rekeyed_for_layer_switch(item, row)));
            if level == depth {
                let Some(found) = found else {
                    return false;
                };
                self.state.cursor = found;
                if let (Some(at), NativeMenuValue::Text { value, cursor, .. }) =
                    (open_path.text_cursor, &mut self.current_item_mut().value)
                {
                    *cursor = at.min(value.chars().count());
                }
                return true;
            }
            let index = found.unwrap_or(at);
            let Some(next) = node
                .children
                .get(index)
                .filter(|next| found.is_some() || renamed_in_place(next, row))
            else {
                self.state.stack.truncate(level);
                self.state.cursor = index;
                return false;
            };
            self.state.stack[level] = index;
            node = next;
        }
        false
    }

    fn stack_labels(&self) -> Vec<&str> {
        let mut node = &*self.root;
        let mut labels = Vec::with_capacity(self.state.stack.len());
        for idx in &self.state.stack {
            let children = &node.children;
            if let Some(next) = children.get(*idx) {
                labels.push(next.label.as_str());
                node = next;
            }
        }
        labels
    }

    fn stack_labels_with_menu(&self) -> Vec<&str> {
        let mut labels = Vec::with_capacity(self.state.stack.len() + 1);
        labels.push("Menu");
        labels.extend(self.stack_labels());
        labels
    }
}

/// The open path as the menu shows it.
pub(crate) struct OpenPath {
    /// The stack's rows and then the cursor's, each told by its key, else its label.
    pub(crate) rows: Vec<String>,
    /// Where the text cursor stands, on a text row.
    text_cursor: Option<usize>,
}

fn row_identity(item: &NativeMenuItem) -> &str {
    item.key.as_deref().unwrap_or(&item.label)
}

/// Whether keyed `item` is the row once keyed `row` before a layer switch moved the active
/// layer's unscoped keys (`behaviorId`, `algorithmStep`) to `layers.N.` keys, or back.
fn rekeyed_for_layer_switch(item: &NativeMenuItem, row: &str) -> bool {
    let Some(key) = item.key.as_deref() else {
        return false;
    };
    let unscoped = |scoped: &str, bare: &str| {
        scoped
            .strip_prefix("layers.")
            .and_then(|rest| rest.split_once('.'))
            .is_some_and(|(layer, rest)| layer.parse::<usize>().is_ok() && rest == bare)
    };
    unscoped(key, row) || unscoped(row, key)
}

/// Whether the unkeyed group `item` is the group once labeled `row`, now with another value
/// after its name (`I1: Pluck`, `V1: Kick`).
fn renamed_in_place(item: &NativeMenuItem, row: &str) -> bool {
    item.key.is_none()
        && !item.children.is_empty()
        && matches!(
            (item.label.split_once(": "), row.split_once(": ")),
            (Some((name, _)), Some((was, _))) if name == was
        )
}
