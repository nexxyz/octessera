//! Typed slots (a layer's behavior, an instrument's type, an FX slot's effect, the Play FX
//! editor) remember each type's values. The active type saves in full; a type the slot is not
//! using saves only what differs from that type's defaults, and loads with the rest filled in.

use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// The values of the types a slot has used and is not using now; the active type's values live
/// where the slot's hot code reads them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct TypeMemory {
    remembered: BTreeMap<String, Value>,
}

impl TypeMemory {
    /// Keeps `old_values` as `old_type`'s and hands back `new_type`'s: what it had, or `defaults`
    /// on its first use. The empty type `none`, and a type left at its defaults, remember
    /// nothing.
    pub(super) fn switch(
        &mut self,
        old_type: &str,
        old_values: Value,
        new_type: &str,
        defaults: impl Fn(&str) -> Value,
    ) -> Value {
        if old_type != "none" && old_values != defaults(old_type) {
            self.remembered.insert(old_type.into(), old_values);
        }
        self.remembered
            .remove(new_type)
            .unwrap_or_else(|| defaults(new_type))
    }

    pub(super) fn members(&self) -> impl Iterator<Item = (&String, &Value)> {
        self.remembered.iter()
    }

    pub(super) fn from_members(members: impl IntoIterator<Item = (String, Value)>) -> Self {
        Self {
            remembered: members.into_iter().collect(),
        }
    }
}

/// What a saved `value` keeps of a type block: every field that differs from `defaults`, an
/// object field by field, anything else whole. `None` when nothing differs.
pub(super) fn saved_diff(value: &Value, defaults: &Value) -> Option<Value> {
    match (value, defaults) {
        (Value::Object(value), Value::Object(defaults)) => {
            let diff = value
                .iter()
                .filter_map(|(key, field)| {
                    let kept = match defaults.get(key) {
                        Some(default) => saved_diff(field, default)?,
                        None => field.clone(),
                    };
                    Some((key.clone(), kept))
                })
                .collect::<Map<_, _>>();
            (!diff.is_empty()).then_some(Value::Object(diff))
        }
        _ => (value != defaults).then(|| value.clone()),
    }
}

/// Fills every field `value` leaves out with the one in `defaults`, at every depth of objects.
pub(super) fn fill_from_defaults(value: &mut Value, defaults: &Value) {
    let (Value::Object(value), Value::Object(defaults)) = (value, defaults) else {
        return;
    };
    for (key, default) in defaults {
        match value.get_mut(key) {
            Some(field) => fill_from_defaults(field, default),
            None => {
                value.insert(key.clone(), default.clone());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{fill_from_defaults, saved_diff};
    use serde_json::json;

    #[test]
    fn a_saved_diff_keeps_only_what_differs_and_fills_back_to_the_same_block() {
        let defaults = json!({ "a": 1, "env": { "attack": 5, "release": 9 }, "list": [1, 2] });
        let edited = json!({ "a": 1, "env": { "attack": 7, "release": 9 }, "list": [1, 3] });
        let diff = saved_diff(&edited, &defaults).expect("edited");
        assert_eq!(diff, json!({ "env": { "attack": 7 }, "list": [1, 3] }));
        let mut loaded = diff;
        fill_from_defaults(&mut loaded, &defaults);
        assert_eq!(loaded, edited);
        assert_eq!(saved_diff(&defaults, &defaults), None);
        let mut empty = json!({});
        fill_from_defaults(&mut empty, &defaults);
        assert_eq!(empty, defaults);
    }
}
