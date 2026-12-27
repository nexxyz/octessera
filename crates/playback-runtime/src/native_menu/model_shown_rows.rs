//! A row that only counts while the rows beside it hold certain values stays in the tree and is
//! hidden while they do not. A binding finds and moves it like any other row, and the row it
//! depends on changes without the tree changing.

use super::binding_picker_rows::shown_binding;
use super::{NativeMenuItem, NativeMenuModel, NativeMenuPick, NativeMenuValue};
use platform_core::ShownWhile;

impl NativeMenuModel {
    /// The places of the rows the open page shows, when it has rows that depend on another: one
    /// open for editing stays until its edit ends.
    pub(crate) fn shown_rows(&self) -> Option<impl Iterator<Item = usize> + Clone + '_> {
        let siblings = self.current_siblings();
        siblings
            .iter()
            .any(|row| matches!(row.pick, NativeMenuPick::ShownWhile(_)))
            .then(|| {
                (0..siblings.len()).filter(|index| {
                    self.state.editing && *index == self.state.cursor
                        || !is_hidden(&siblings[*index], siblings)
                })
            })
    }

    /// Where the cursor stands among the `shown` rows, on its own or else on the next one below,
    /// and how many they are.
    pub(super) fn cursor_among(&self, shown: impl Iterator<Item = usize>) -> (usize, usize) {
        let (above, total) = shown.fold((0, 0usize), |(above, total), index| {
            (above + usize::from(index < self.state.cursor), total + 1)
        });
        (above.min(total.saturating_sub(1)), total)
    }

    /// A cursor whose row another row's change hid moves to the next row shown, once its edit ends.
    pub(crate) fn leave_hidden_row(&mut self) {
        if self.state.editing
            || self.current_siblings().is_empty()
            || !is_hidden(self.current_item(), self.current_siblings())
        {
            return;
        }
        if let Some(cursor) = self.shown_row_from_cursor(0) {
            self.state.cursor = cursor;
        }
    }

    /// Whether the menu hides the row with `key` now, or a group above it; never the row open for
    /// editing, nor a key no row carries.
    pub(crate) fn hides_key(&self, key: &str) -> bool {
        if self.state.editing && self.current_key() == Some(key) {
            return false;
        }
        let mut siblings = self.root.children.as_slice();
        self.root.chain(key).into_iter().flatten().any(|item| {
            let hidden = is_hidden(item, siblings);
            siblings = &item.children;
            hidden
        })
    }

    /// The place of the shown row `delta` rows from the cursor, on a page that hides some.
    pub(super) fn shown_row_from_cursor(&self, delta: i8) -> Option<usize> {
        let mut shown = self.shown_rows()?;
        let (place, total) = self.cursor_among(shown.clone());
        let next = place.saturating_add_signed(isize::from(delta));
        shown.nth(next.min(total.saturating_sub(1)))
    }
}

/// Whether `item` is out of effect by what the rows beside it among `siblings` hold.
pub(super) fn is_hidden(item: &NativeMenuItem, siblings: &[NativeMenuItem]) -> bool {
    let NativeMenuPick::ShownWhile(shown_while) = item.pick else {
        return false;
    };
    let value_of = |field: &str| {
        let row = siblings.iter().find(|row| {
            let above = row.key.as_deref().and_then(|key| key.strip_suffix(field));
            above.is_some_and(|above| above.ends_with('.'))
        });
        row.map(|row| &row.value)
    };
    let picks = |field: &str, option: &str| {
        matches!(value_of(field), Some(NativeMenuValue::Enum { options, selected })
            if options.get(*selected).is_some_and(|picked| picked == option))
    };
    let number_of = |field: &str| match value_of(field) {
        Some(NativeMenuValue::Number { value, .. }) => Some(*value),
        _ => None,
    };
    let shown = match shown_while {
        ShownWhile::Picked { field, option } => picks(field, option),
        ShownWhile::PickedOther { field, option } => !picks(field, option),
        ShownWhile::On(field) => {
            matches!(value_of(field), Some(NativeMenuValue::Bool { value: true }))
        }
        ShownWhile::AnyAbove { limit, groups } => groups.iter().any(|fields| {
            let mut numbers = fields.iter().map(|field| number_of(field));
            numbers.all(|number| number.is_some_and(|number| number > limit))
        }),
        ShownWhile::Below { field, limit } => number_of(field).is_some_and(|number| number < limit),
        ShownWhile::TargetPicked => siblings
            .windows(2)
            .find(|rows| std::ptr::eq(&rows[1], item))
            .is_some_and(|rows| shown_binding(&rows[0]).is_some()),
    };
    !shown
}
