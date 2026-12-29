//! Hand-drawn step patterns on a canvas of 8x8 pages, one of which plays: the layer's Link scanning
//! reads it. Advance turns the page every N of the layer's own steps (its Step Rate), counted from
//! Play, independent of scanning. The grid shows and edits that page, or another one while Prepare
//! holds it (see `turns`). Each lit tile plays at its level (see `levels`); a tap on a lit tile
//! switches it off at the release, unless a turn of Main while it is held stepped its level.
mod levels;
mod pages;
mod turns;

use crate::behavior::{
    ActionAnswer, BehaviorConfigItem, BehaviorContext, BehaviorRenderModel, DeviceInput, ShownWhile,
};
use crate::behaviors::native_impl::config_items::{
    action_item, bool_item, clear_grid_item, number_item,
};
use crate::behaviors::native_impl::state_codec::{array_items, number_field};
use crate::behaviors::{
    BehaviorWorld, KeptAtRestart, LitTile, Pages, PlayStyle, PAGE_X, PAGE_Y, PREPARE,
};
use crate::grid::{grid_index, GRID_HEIGHT, GRID_WIDTH};
use levels::{all_default, fitted, LevelRows, MED, OFF};
use pages::{next_page, page_after, store_page, turns_to, StoredPage, MAX_PAGES_PER_AXIS};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use turns::{
    fit_pages, look_at, page_tiles, prepare, show_page, turn_is_due, turn_to, turns_before,
};

const TILE_COUNT: usize = GRID_WIDTH * GRID_HEIGHT;
const MAX_ADVANCE_STEPS: usize = 64;
const CLEAR_ALL_PAGES: &str = "clearAllPages";

fn one() -> usize {
    1
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SequencerState {
    pub width: usize,
    pub height: usize,
    /// The page that plays, `page_x`, `page_y`.
    pub tiles: Vec<bool>,
    /// Each tile's level beside `tiles`, left out while every lit tile is at Med.
    #[serde(default, skip_serializing_if = "all_default")]
    pub levels: Vec<u8>,
    #[serde(flatten)]
    pub level_rows: LevelRows,
    #[serde(default = "one", rename = "pagesX")]
    pub pages_x: usize,
    #[serde(default = "one", rename = "pagesY")]
    pub pages_y: usize,
    #[serde(default = "one", rename = "pageX")]
    pub page_x: usize,
    #[serde(default = "one", rename = "pageY")]
    pub page_y: usize,
    /// Turn to the next page every this many steps; 0 is off.
    #[serde(default, rename = "advanceSteps")]
    pub advance_steps: usize,
    /// Every drawn page. Absent in single-page saves, whose `tiles` are page 1, 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pages: Option<Vec<StoredPage>>,
    /// Steps played since Play; cleared when the transport restarts.
    #[serde(default, rename = "tickCounter")]
    pub tick_counter: usize,
    /// The page the next step plays, a turn due on it aside: the one that plays, or on a page that
    /// stands still the one its turns have come to.
    #[serde(skip)]
    page_due: (usize, usize),
    /// Whether the player picked `page_due` since the last step, so that Advance does not turn it on
    /// the next one.
    #[serde(skip)]
    picked: bool,
    /// The page Prepare shows and edits; none while it is off, where that is the one that plays.
    #[serde(skip)]
    prepared: Option<(usize, usize)>,
    /// The held lit tiles whose presses wait for their releases to switch them off.
    #[serde(skip)]
    pending_offs: Vec<usize>,
}

/// The page counts of a canvas with more than one page.
const SEVERAL_PAGES: &[&[&str]] = &[&["pagesX"], &["pagesY"]];

/// `item`, shown while one of the `counts` of pages is above 1.
fn while_paged(
    counts: &'static [&'static [&'static str]],
    item: BehaviorConfigItem,
) -> BehaviorConfigItem {
    BehaviorConfigItem {
        shown_while: Some(ShownWhile::AnyAbove {
            limit: 1,
            groups: counts,
        }),
        ..item
    }
}

impl BehaviorWorld for SequencerState {
    fn play_style() -> PlayStyle {
        PlayStyle::GridSequencer
    }

    fn lit_tile() -> LitTile {
        LitTile::Silent
    }

    fn draws_random_numbers() -> bool {
        false
    }

    fn init(config: Value) -> Result<SequencerState, String> {
        let empty = serde_json::json!({
            "width": GRID_WIDTH,
            "height": GRID_HEIGHT,
            "tiles": vec![false; TILE_COUNT],
        });
        let mut merged = empty;
        if let (Some(target), Some(config)) = (merged.as_object_mut(), config.as_object()) {
            let keys = ["pagesX", "pagesY", "pageX", "pageY", "advanceSteps"];
            for key in keys.into_iter().chain(LevelRows::KEYS) {
                if let Some(value) = config.get(key) {
                    target.insert(key.into(), value.clone());
                }
            }
        }
        SequencerState::restore(merged)
    }

    fn on_input(
        state: SequencerState,
        input: DeviceInput,
        _context: &mut BehaviorContext,
    ) -> SequencerState {
        let mut next = state;
        match input {
            DeviceInput::GridPress { x, y } if x < GRID_WIDTH && y < GRID_HEIGHT => {
                let index = grid_index(x, y);
                if page_tiles(&next, next.page_seen()).0[index] {
                    next.pending_offs.push(index);
                } else {
                    next.set_tile(index, MED);
                }
            }
            DeviceInput::GridRelease { x, y } if x < GRID_WIDTH && y < GRID_HEIGHT => {
                let index = grid_index(x, y);
                if next.pending_offs.contains(&index) {
                    next.pending_offs.retain(|tile| *tile != index);
                    next.set_tile(index, OFF);
                }
            }
            DeviceInput::GridAdjust { x, y, delta } if x < GRID_WIDTH && y < GRID_HEIGHT => {
                let index = grid_index(x, y);
                next.pending_offs.retain(|tile| *tile != index);
                let (_, levels) = page_tiles(&next, next.page_seen());
                let stepped = next.level_rows.stepped(levels[index], delta);
                if let Some(code) = stepped.filter(|_| delta != 0) {
                    next.set_tile(index, code);
                }
            }
            DeviceInput::BehaviorAction(action) if action.action_type == CLEAR_ALL_PAGES => {
                next.pages = Some(Vec::new());
                next.pending_offs.clear();
                show_page(&mut next);
            }
            _ => {}
        }
        next
    }

    /// Counts every step from Play, so Advance switched on mid-play turns on the song's steps,
    /// and turns the page on every `advance_steps`-th step after the first: with Step Rate 1/1
    /// and 1 step the view changes on each new bar.
    fn on_tick(state: SequencerState, _context: &mut BehaviorContext) -> SequencerState {
        let mut next = state;
        if turn_is_due(&next) && !next.picked {
            next.page_due = next_page(next.page_due, next.pages_x, next.pages_y);
        }
        next.picked = false;
        next.tick_counter += 1;
        let due = next.page_due;
        turn_to(&mut next, due);
        next
    }

    /// Empties the page seen; the other pages stay.
    fn clear_grid(state: &mut SequencerState) {
        let seen = state.page_seen();
        let pages = state.pages.get_or_insert_with(Vec::new);
        pages.retain(|page| (page.x, page.y) != seen);
        state.pending_offs.clear();
        show_page(state);
    }

    fn action_answer(_state: &SequencerState, action_type: &str) -> Option<ActionAnswer> {
        (action_type == CLEAR_ALL_PAGES).then_some(ActionAnswer {
            toast: "All pages cleared",
            turned: None,
        })
    }

    /// Stop or reset restarts the count and, while Advance turns pages, the song from page 1, 1.
    fn reset_transport_phase(state: &mut SequencerState) {
        state.tick_counter = 0;
        state.picked = false;
        state.page_due = (state.page_x, state.page_y);
        if state.advance_steps > 0 {
            turn_to(state, (1, 1));
        }
    }

    /// While Advance turns pages the cycle is all of them, so the step also says which page is due.
    /// It is the step counted, or the next one after it that plays this page at this place.
    fn step_in_cycle(state: &SequencerState) -> Option<(usize, usize)> {
        let pages = state.pages_x * state.pages_y;
        (state.advance_steps > 0 && pages > 1).then(|| {
            let turned = turns_before(state, state.tick_counter)
                + usize::from(state.picked && turn_is_due(state));
            let turns_ahead = pages + turns_to(state.page_due, state.pages_x) - turned % pages;
            let step = state.tick_counter + turns_ahead % pages * state.advance_steps;
            (step, pages * state.advance_steps)
        })
    }

    /// With Advance off the page is the player's pick and stays.
    fn stand_at(state: &mut SequencerState, step: usize) {
        state.tick_counter = step;
        state.picked = false;
        if state.advance_steps > 0 {
            state.page_due = page_after(turns_before(state, step), state.pages_x, state.pages_y);
        }
    }

    /// The drawn pages and the steps counted stay, Prepare goes on, and a tap on a lit tile still
    /// switches it off at its release while its page stays seen.
    fn keep_handmade(state: &mut SequencerState, before: SequencerState) {
        let seen = before.page_seen();
        if Self::step_in_cycle(&before).is_none() {
            state.tick_counter = before.tick_counter;
        }
        state.pages = before.pages;
        show_page(state);
        state.prepared = before.prepared;
        if state.page_seen() == seen {
            state.pending_offs = before.pending_offs;
        }
    }

    /// The drawn pages, on the page that plays, also while the settings show another.
    fn restart_with(state: &Self, mut config: Value) -> (KeptAtRestart, Value) {
        if let Value::Object(config) = &mut config {
            config.insert(PAGE_X.into(), state.page_x.into());
            config.insert(PAGE_Y.into(), state.page_y.into());
        }
        (KeptAtRestart::World, config)
    }

    fn pages(state: &SequencerState) -> Option<Pages> {
        Some(state.canvas())
    }

    fn play_page_due(state: &mut SequencerState) {
        let due = state.page_due;
        turn_to(state, due);
    }

    fn turn_page(state: &mut SequencerState, page: (usize, usize)) {
        turn_to(state, page);
        state.picked = true;
    }

    fn render_model(state: &SequencerState) -> BehaviorRenderModel {
        state.model_of(&state.tiles, &state.levels)
    }

    fn seen_model(state: &SequencerState) -> BehaviorRenderModel {
        let (tiles, levels) = page_tiles(state, state.page_seen());
        state.model_of(&tiles, &levels)
    }

    fn set_setting(state: &mut Self, key: &str, value: &Value) -> bool {
        let number = value.as_u64().unwrap_or(0) as usize;
        match key {
            "advanceSteps" => {
                state.advance_steps = number;
                if number == 0 {
                    state.page_due = (state.page_x, state.page_y);
                }
            }
            "pagesX" => {
                state.pages_x = number;
                fit_pages(state);
            }
            "pagesY" => {
                state.pages_y = number;
                fit_pages(state);
            }
            PAGE_X => look_at(state, (number, state.page_seen().1)),
            PAGE_Y => look_at(state, (state.page_seen().0, number)),
            PREPARE => {
                let on = value == true && state.pages_x * state.pages_y > 1;
                prepare(state, on.then(|| state.page_seen()));
            }
            _ => return state.level_rows.set(key, value),
        }
        true
    }

    fn tile_level_label(state: &SequencerState, x: usize, y: usize) -> Option<&'static str> {
        let index = (x < GRID_WIDTH && y < GRID_HEIGHT).then(|| grid_index(x, y))?;
        let (tiles, levels) = page_tiles(state, state.page_seen());
        Some(state.level_rows.label(tiles[index], levels[index]))
    }

    /// In Low/Med/High, not in On/Off.
    fn tile_levels_turn(state: &SequencerState) -> bool {
        state.level_rows.mode == levels::LevelMode::LowMedHigh
    }

    fn config_menu() -> Vec<BehaviorConfigItem> {
        let max = MAX_PAGES_PER_AXIS as i32;
        vec![
            number_item("pagesX", "Pages X", 1, max, 1),
            number_item("pagesY", "Pages Y", 1, max, 1),
            while_paged(&[&["pagesX"]], number_item(PAGE_X, "Page X", 1, max, 1)),
            while_paged(&[&["pagesY"]], number_item(PAGE_Y, "Page Y", 1, max, 1)),
            while_paged(SEVERAL_PAGES, bool_item(PREPARE, "Prepare")),
            while_paged(
                SEVERAL_PAGES,
                number_item("advanceSteps", "Advance", 0, MAX_ADVANCE_STEPS as i32, 1),
            ),
        ]
        .into_iter()
        .chain(LevelRows::config_items())
        .chain([
            clear_grid_item(),
            while_paged(
                SEVERAL_PAGES,
                BehaviorConfigItem {
                    asks_first: Some(
                        "Clear every page? Pages outside the current Pages X and Pages Y go too.",
                    ),
                    ..action_item(CLEAR_ALL_PAGES, "Clear All Pages")
                },
            ),
        ])
        .collect()
    }

    /// A plain single page saves as before pages existed, plus the count of steps played while
    /// there is one; pages kept outside a 1x1 canvas still save. Level rows at their defaults
    /// and levels all at Med are left out, so `tiles` alone still reads as the pattern.
    fn save(state: &SequencerState) -> Result<Value, String> {
        let mut value = serde_json::to_value(state).map_err(|error| error.to_string())?;
        if let Some(object) = value.as_object_mut() {
            state.level_rows.strip_defaults(object);
        }
        let single_page = state.pages_x == 1
            && state.pages_y == 1
            && state.advance_steps == 0
            && state
                .pages
                .iter()
                .flatten()
                .all(|page| (page.x, page.y) == (1, 1));
        if let (true, Some(object)) = (single_page, value.as_object_mut()) {
            for key in [
                "pagesX",
                "pagesY",
                "pageX",
                "pageY",
                "advanceSteps",
                "pages",
            ] {
                object.remove(key);
            }
            if state.tick_counter == 0 {
                object.remove("tickCounter");
            }
        }
        Ok(value)
    }

    /// A save read field by field: an unreadable field takes its default, an unreadable page is
    /// left out.
    fn restore(data: Value) -> Result<SequencerState, String> {
        let page_number = |key| number_field(&data, key, 1, 1, MAX_PAGES_PER_AXIS as u64) as usize;
        Ok(normalized(SequencerState {
            width: GRID_WIDTH,
            height: GRID_HEIGHT,
            tiles: array_items(&data, "tiles")
                .unwrap_or_default()
                .iter()
                .map(|tile| tile.as_bool().unwrap_or(false))
                .collect(),
            levels: level_items(&data),
            level_rows: LevelRows::read(&data),
            pages_x: page_number("pagesX"),
            pages_y: page_number("pagesY"),
            page_x: page_number("pageX"),
            page_y: page_number("pageY"),
            advance_steps: number_field(&data, "advanceSteps", 0, 0, MAX_ADVANCE_STEPS as u64)
                as usize,
            pages: array_items(&data, "pages").map(|pages| {
                pages
                    .iter()
                    .filter_map(|page| StoredPage::deserialize(page).ok())
                    .collect()
            }),
            tick_counter: number_field(&data, "tickCounter", 0, 0, u64::from(u32::MAX)) as usize,
            page_due: (1, 1),
            picked: false,
            prepared: None,
            pending_offs: Vec::new(),
        }))
    }
}

/// Clamps the canvas and view after a config change or an older save, and shows the page in
/// view. A save without `pages` (single-page, or from before pages) holds page 1, 1 in `tiles`.
fn normalized(mut state: SequencerState) -> SequencerState {
    state.tiles.resize(TILE_COUNT, false);
    state.levels = fitted(&state.tiles, &state.levels);
    state.width = GRID_WIDTH;
    state.height = GRID_HEIGHT;
    if state.pages.is_none() {
        let mut pages = Vec::new();
        store_page(&mut pages, 1, 1, &state.tiles, &state.levels);
        state.pages = Some(pages);
    }
    state.pages_x = state.pages_x.clamp(1, MAX_PAGES_PER_AXIS);
    state.pages_y = state.pages_y.clamp(1, MAX_PAGES_PER_AXIS);
    state.advance_steps = state.advance_steps.min(MAX_ADVANCE_STEPS);
    state.page_due = (state.page_x, state.page_y);
    fit_pages(&mut state);
    show_page(&mut state);
    state
}

/// The saved levels, an unreadable one read as missing.
fn level_items(data: &Value) -> Vec<u8> {
    array_items(data, "levels")
        .unwrap_or_default()
        .iter()
        .map(|code| code.as_u64().map_or(u8::MAX, |code| code.min(255) as u8))
        .collect()
}

impl SequencerState {
    /// Sets tile `index` to level `code`, lit unless off, on the page seen.
    fn set_tile(&mut self, index: usize, code: u8) {
        let page = self.page_seen();
        let (mut tiles, mut levels) = page_tiles(self, page);
        tiles[index] = code != OFF;
        levels[index] = code;
        let pages = self.pages.get_or_insert_with(Vec::new);
        store_page(pages, page.0, page.1, &tiles, &levels);
        if page == (self.page_x, self.page_y) {
            (self.tiles, self.levels) = (tiles, levels);
        }
    }

    /// `tiles` in the palette's stable color, in Low/Med/High in the color of their `levels`.
    fn model_of(&self, tiles: &[bool], levels: &[u8]) -> BehaviorRenderModel {
        let rows = &self.level_rows;
        BehaviorRenderModel {
            tiles: tiles.to_vec(),
            palette: crate::BehaviorRenderPalette {
                active: crate::palette::WHITE,
                inactive: crate::palette::BLACK,
                stable: crate::palette::YELLOW,
            },
            trigger_types: None,
            tile_colors: (rows.mode == levels::LevelMode::LowMedHigh)
                .then(|| levels.iter().map(|code| levels::color(*code)).collect()),
            tile_intensities: Some(std::array::from_fn(|tile| {
                rows.tile_intensity(levels.get(tile).copied().unwrap_or(MED))
            })),
        }
    }
}

#[cfg(test)]
mod level_tests;
#[cfg(test)]
mod tests;
