use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::{Deref, DerefMut};

use super::model_search::find_item_path_by_key;
use super::NativeMenuItem;

/// The menu tree and where the keys looked up in it sit, so a value moving again and again (an
/// Aux sweep, a mapping) skips the full-tree search, also for a key no row shows now. A
/// remembered path counts only while the row it leads to still carries the key; a key found
/// nowhere counts until the tree is changed, which any mutable borrow of it may do.
#[derive(Clone, Debug)]
pub struct MenuTree {
    root: NativeMenuItem,
    paths: RefCell<HashMap<String, Option<Vec<usize>>>>,
    #[cfg(test)]
    tree_searches: std::cell::Cell<usize>,
    #[cfg(test)]
    pub(crate) closed: std::cell::Cell<bool>,
}

impl From<NativeMenuItem> for MenuTree {
    fn from(root: NativeMenuItem) -> Self {
        Self {
            root,
            paths: RefCell::default(),
            #[cfg(test)]
            tree_searches: std::cell::Cell::default(),
            #[cfg(test)]
            closed: std::cell::Cell::default(),
        }
    }
}

impl Deref for MenuTree {
    type Target = NativeMenuItem;

    #[cfg_attr(test, track_caller)]
    fn deref(&self) -> &NativeMenuItem {
        #[cfg(test)]
        self.assert_open();
        &self.root
    }
}

impl DerefMut for MenuTree {
    #[cfg_attr(test, track_caller)]
    fn deref_mut(&mut self) -> &mut NativeMenuItem {
        #[cfg(test)]
        self.assert_open();
        self.paths.get_mut().retain(|_, path| path.is_some());
        &mut self.root
    }
}

impl PartialEq for MenuTree {
    fn eq(&self, other: &Self) -> bool {
        self.root == other.root
    }
}

impl Eq for MenuTree {}

impl MenuTree {
    pub(super) fn find(&self, key: &str) -> Option<&NativeMenuItem> {
        item_at(&self.root, &self.path_for(key)?)
    }

    /// The row with `key`, for a change of its value; rows come and go through `DerefMut`.
    pub(super) fn find_mut(&mut self, key: &str) -> Option<&mut NativeMenuItem> {
        let path = self.path_for(key)?;
        path.iter()
            .try_fold(&mut self.root, |item, index| item.children.get_mut(*index))
    }

    /// The row with `key`, for a change of what it is or of its own rows.
    pub(super) fn item_mut(&mut self, key: &str) -> Option<&mut NativeMenuItem> {
        let path = self.path_for(key)?;
        path.iter()
            .try_fold(&mut **self, |item, index| item.children.get_mut(*index))
    }

    /// The group whose own rows hold `key`, for a change of its label or rows.
    pub(super) fn group_mut(&mut self, key: &str) -> Option<&mut NativeMenuItem> {
        let path = self.path_for(key)?;
        let (_, group) = path.split_last()?;
        group
            .iter()
            .try_fold(&mut **self, |item, index| item.children.get_mut(*index))
    }

    /// The row at `cursor` of the page `stack` opens, each index held to the rows there are, for
    /// a change of its value.
    pub(super) fn row_mut(&mut self, stack: &[usize], cursor: usize) -> &mut NativeMenuItem {
        #[cfg(test)]
        self.assert_open();
        let mut node = &mut self.root;
        for index in stack {
            if node.children.is_empty() {
                break;
            }
            let bounded = (*index).min(node.children.len() - 1);
            node = &mut node.children[bounded];
        }
        let index = cursor.min(node.children.len().saturating_sub(1));
        &mut node.children[index]
    }

    /// The rows from the top level down to the row with `key`.
    pub(super) fn chain(&self, key: &str) -> Option<Vec<&NativeMenuItem>> {
        let path = self.path_for(key)?;
        let mut item = &self.root;
        let mut chain = Vec::with_capacity(path.len());
        for index in path {
            item = item.children.get(index)?;
            chain.push(item);
        }
        Some(chain)
    }

    #[cfg(test)]
    pub(crate) fn tree_searches(&self) -> usize {
        self.tree_searches.get()
    }

    #[cfg(test)]
    #[track_caller]
    fn assert_open(&self) {
        assert!(!self.closed.get(), "the menu tree is read while it waits");
    }

    fn path_for(&self, key: &str) -> Option<Vec<usize>> {
        #[cfg(test)]
        self.assert_open();
        let mut paths = self.paths.borrow_mut();
        match paths.get(key) {
            Some(None) => return None,
            Some(Some(path))
                if item_at(&self.root, path)
                    .is_some_and(|item| item.key.as_deref() == Some(key)) =>
            {
                return Some(path.clone());
            }
            _ => {}
        }
        #[cfg(test)]
        self.tree_searches.set(self.tree_searches.get() + 1);
        let mut path = Vec::new();
        let path = find_item_path_by_key(&self.root, key, &mut path).then_some(path);
        paths.insert(key.to_owned(), path.clone());
        path
    }
}

fn item_at<'a>(root: &'a NativeMenuItem, path: &[usize]) -> Option<&'a NativeMenuItem> {
    path.iter()
        .try_fold(root, |item, index| item.children.get(*index))
}
