use super::format::{abbreviate_path, section_color_from_path};
use super::help::canonicalize_help_path;
use super::model_navigation_memory::navigation_memory_allowed;
use super::{NativeMenuItem, NativeMenuModel, NativeMenuPick};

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
        let mut node = &self.root;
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
        let mut node = &self.root;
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
        let mut node = &mut self.root;
        for idx in self.state.stack.iter().copied() {
            if node.children.is_empty() {
                break;
            }
            let bounded = idx.min(node.children.len().saturating_sub(1));
            node = &mut node.children[bounded];
        }
        let idx = self.state.cursor.min(node.children.len().saturating_sub(1));
        &mut node.children[idx]
    }

    /// The key of the item whose children are the open page.
    pub(super) fn open_page_key(&self) -> Option<&str> {
        if self.state.stack.is_empty() {
            return None;
        }
        self.current_node().key.as_deref()
    }

    pub(super) fn current_node(&self) -> &NativeMenuItem {
        let mut node = &self.root;
        for idx in &self.state.stack {
            if node.children.is_empty() {
                break;
            }
            node = &node.children[*idx.min(&node.children.len().saturating_sub(1))];
        }
        node
    }

    fn stack_labels(&self) -> Vec<&str> {
        let mut node = &self.root;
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
