//! The sequencer canvas: a rectangle of 8x8 pages, one of them in view.
use super::levels::all_default;
use serde::{Deserialize, Serialize};

pub const MAX_PAGES_PER_AXIS: usize = 4;

/// One stored page; pages never touched are not stored.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredPage {
    pub x: usize,
    pub y: usize,
    pub tiles: Vec<bool>,
    /// Each tile's level beside `tiles`, left out while every lit tile is at Med.
    #[serde(default, skip_serializing_if = "all_default")]
    pub levels: Vec<u8>,
}

pub fn stored_page(pages: &[StoredPage], x: usize, y: usize) -> Option<&StoredPage> {
    pages.iter().find(|page| page.x == x && page.y == y)
}

/// Writes `tiles` at their `levels` as page (x, y), dropping the entry again when the page is
/// empty.
pub fn store_page(pages: &mut Vec<StoredPage>, x: usize, y: usize, tiles: &[bool], levels: &[u8]) {
    pages.retain(|page| page.x != x || page.y != y);
    if tiles.iter().any(|tile| *tile) {
        pages.push(StoredPage {
            x,
            y,
            tiles: tiles.to_vec(),
            levels: levels.to_vec(),
        });
        pages.sort_by_key(|page| (page.y, page.x));
    }
}

/// The page after (x, y) in reading order: along the row of pages, then up to the next row,
/// wrapping to the first page. Pages are 1-based.
pub fn next_page(page: (usize, usize), pages_x: usize, pages_y: usize) -> (usize, usize) {
    page_after(turns_to(page, pages_x) + 1, pages_x, pages_y)
}

/// How many turns from page 1, 1 lead to `page` the first time.
pub fn turns_to((x, y): (usize, usize), pages_x: usize) -> usize {
    (y - 1) * pages_x + x - 1
}

/// The page `turns` turns after page 1, 1.
pub fn page_after(turns: usize, pages_x: usize, pages_y: usize) -> (usize, usize) {
    let page = turns % (pages_x * pages_y);
    (page % pages_x + 1, page / pages_x + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_advance_along_the_row_then_up() {
        assert_eq!(next_page((1, 1), 2, 2), (2, 1));
        assert_eq!(next_page((2, 1), 2, 2), (1, 2));
        assert_eq!(next_page((2, 2), 2, 2), (1, 1));
        assert_eq!(next_page((3, 1), 3, 1), (1, 1));
        assert_eq!(next_page((1, 1), 1, 1), (1, 1));
    }

    #[test]
    fn empty_pages_are_not_stored() {
        let mut pages = Vec::new();
        let mut tiles = vec![false; 64];
        tiles[3] = true;
        store_page(&mut pages, 2, 1, &tiles, &[0; 64]);
        assert_eq!(stored_page(&pages, 2, 1).unwrap().tiles, tiles);
        store_page(&mut pages, 2, 1, &[false; 64], &[0; 64]);
        assert!(pages.is_empty());
    }
}
