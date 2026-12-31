use super::{NativeMenuAction, NativeMenuItem, NativeMenuValue};

pub(super) fn find_item_by_key<'a>(
    node: &'a NativeMenuItem,
    key: &str,
) -> Option<&'a NativeMenuItem> {
    if node.key.as_deref() == Some(key) {
        return Some(node);
    }
    for child in &node.children {
        if let Some(found) = find_item_by_key(child, key) {
            return Some(found);
        }
    }
    None
}

pub(super) fn find_item_by_action<'a>(
    node: &'a NativeMenuItem,
    action: &NativeMenuAction,
) -> Option<&'a NativeMenuItem> {
    if matches!(&node.value, NativeMenuValue::Action(current) if current == action) {
        return Some(node);
    }
    node.children
        .iter()
        .find_map(|child| find_item_by_action(child, action))
}

pub(super) fn update_items(node: &mut NativeMenuItem, update: &mut dyn FnMut(&mut NativeMenuItem)) {
    update(node);
    for child in &mut node.children {
        update_items(child, update);
    }
}

pub(super) fn replace_item_label(node: &mut NativeMenuItem, old: &str, new: &str) -> bool {
    let mut changed = false;
    if node.label == old {
        node.label = new.to_string();
        changed = true;
    }
    for child in &mut node.children {
        changed |= replace_item_label(child, old, new);
    }
    changed
}

pub(super) fn find_item_path_by_key(
    node: &NativeMenuItem,
    key: &str,
    path: &mut Vec<usize>,
) -> bool {
    if node.key.as_deref() == Some(key) {
        return true;
    }
    for (index, child) in node.children.iter().enumerate() {
        path.push(index);
        if find_item_path_by_key(child, key, path) {
            return true;
        }
        path.pop();
    }
    false
}
