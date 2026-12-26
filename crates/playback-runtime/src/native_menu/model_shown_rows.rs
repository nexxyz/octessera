//! A layer's Build page keeps every setting of its behavior in the tree and shows those in
//! effect. A hidden row stays in place, so a binding finds and moves it like any other row, and
//! the row it depends on changes without the tree changing.

use super::section_labels::BUILD_LABEL;
use super::{NativeMenuItem, NativeMenuModel, NativeMenuPick, NativeMenuValue};
use platform_core::ShownWhile;

impl NativeMenuModel {
    /// The places of the rows the open page shows, when it is a layer's Build page with rows
    /// that depend on another; no other page hides any.
    pub(crate) fn shown_build_rows(&self) -> Option<impl Iterator<Item = usize> + Clone + '_> {
        if !self.is_layer_build_page() {
            return None;
        }
        let siblings = self.current_siblings();
        siblings
            .iter()
            .any(|row| matches!(row.pick, NativeMenuPick::ShownWhile(_)))
            .then(|| (0..siblings.len()).filter(|index| !is_hidden(&siblings[*index], siblings)))
    }

    /// Where the cursor stands among the `shown` rows, on its own or else on the next one below,
    /// and how many they are.
    pub(super) fn cursor_among(&self, shown: impl Iterator<Item = usize>) -> (usize, usize) {
        let (above, total) = shown.fold((0, 0usize), |(above, total), index| {
            (above + usize::from(index < self.state.cursor), total + 1)
        });
        (above.min(total.saturating_sub(1)), total)
    }

    /// A cursor whose row another row's change hid ends its edit and moves to the next row shown.
    pub(crate) fn leave_hidden_row(&mut self) {
        if !self.is_layer_build_page() || self.current_siblings().is_empty() {
            return;
        }
        if !is_hidden(self.current_item(), self.current_siblings()) {
            return;
        }
        if let Some(cursor) = self.shown_row_from_cursor(0) {
            self.state.editing = false;
            self.state.cursor = cursor;
        }
    }

    /// The place of the shown row `delta` rows from the cursor, on a page that hides some.
    pub(super) fn shown_row_from_cursor(&self, delta: i8) -> Option<usize> {
        let mut shown = self.shown_build_rows()?;
        let (place, total) = self.cursor_among(shown.clone());
        let next = place.saturating_add_signed(isize::from(delta));
        shown.nth(next.min(total.saturating_sub(1)))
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

/// Whether `item` is out of effect by what the rows beside it among `siblings` hold.
pub(super) fn is_hidden(item: &NativeMenuItem, siblings: &[NativeMenuItem]) -> bool {
    let NativeMenuPick::ShownWhile(shown_while) = item.pick else {
        return false;
    };
    let value_of = |field: &str| {
        let row = siblings.iter().find(|row| {
            let named = row.key.as_deref().and_then(|key| key.rsplit_once('.'));
            named.is_some_and(|(_, name)| name == field)
        });
        row.map(|row| &row.value)
    };
    let shown = match shown_while {
        ShownWhile::Picked { field, option } => {
            matches!(value_of(field), Some(NativeMenuValue::Enum { options, selected })
                if options.get(*selected).is_some_and(|picked| picked == option))
        }
        ShownWhile::AnyAboveOne(fields) => fields.iter().any(|field| {
            matches!(value_of(field), Some(NativeMenuValue::Number { value, .. }) if *value > 1)
        }),
    };
    !shown
}
