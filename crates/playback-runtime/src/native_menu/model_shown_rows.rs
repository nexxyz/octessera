//! A layer's Build page keeps every setting of its behavior in the tree and shows those in
//! effect. A hidden row stays in place, so a binding finds and moves it like any other row, and
//! the row it depends on changes without the tree changing.

use super::section_labels::BUILD_LABEL;
use super::{NativeMenuItem, NativeMenuModel, NativeMenuPick, NativeMenuValue};

impl NativeMenuModel {
    /// The places of the rows the open page shows when it is a layer's Build page, the only
    /// page that hides any.
    pub(crate) fn shown_build_rows(&self) -> Option<Vec<usize>> {
        self.is_layer_build_page().then(|| {
            let siblings = self.current_siblings();
            (0..siblings.len())
                .filter(|index| !is_hidden(&siblings[*index], siblings))
                .collect()
        })
    }

    /// Where the cursor stands among the `shown` rows: on its own, else on the next one below.
    pub(super) fn cursor_among(&self, shown: &[usize]) -> usize {
        shown
            .iter()
            .position(|index| *index >= self.state.cursor)
            .unwrap_or(shown.len().saturating_sub(1))
    }

    /// A cursor whose row another row's change hid ends its edit and moves to the next row shown.
    pub(crate) fn leave_hidden_row(&mut self) {
        if !self.is_layer_build_page() || self.current_siblings().is_empty() {
            return;
        }
        if !is_hidden(self.current_item(), self.current_siblings()) {
            return;
        }
        if let Some(shown) = self.shown_build_rows() {
            self.state.editing = false;
            self.state.cursor = shown[self.cursor_among(&shown)];
        }
    }

    fn is_layer_build_page(&self) -> bool {
        self.state.stack.len() == 2
            && self
                .root
                .children
                .get(self.state.stack[0])
                .is_some_and(|section| section.label == BUILD_LABEL)
    }
}

fn is_hidden(item: &NativeMenuItem, siblings: &[NativeMenuItem]) -> bool {
    let NativeMenuPick::ShownWhile { field, option } = item.pick else {
        return false;
    };
    !siblings.iter().any(|row| {
        let named = row.key.as_deref().and_then(|key| key.rsplit_once('.'));
        named.is_some_and(|(_, name)| name == field)
            && matches!(&row.value, NativeMenuValue::Enum { options, selected }
                if options.get(*selected).is_some_and(|picked| picked == option))
    })
}
