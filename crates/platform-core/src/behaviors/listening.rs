//! The behaviors that draw what they hear: a bar in every column for volumes and frequency bands,
//! a line across the grid for a wave. They hold nothing of their own but the sound of the moment.

use super::native_impl::grid_transitions::{trigger_types_from_tiles, TILE_COUNT};
use super::native_impl::tile_strength::{default_intensities, strength_intensity};
use super::BehaviorWorld;
use crate::behavior::{
    BehaviorContext, BehaviorRenderModel, BehaviorRenderPalette, DeviceInput, HeardForm,
    TileTriggerType,
};
use crate::grid::{grid_index, GRID_HEIGHT, GRID_WIDTH};
use crate::palette::{BLACK, BLUE, GREEN, MAGENTA, WHITE};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::marker::PhantomData;

const FULL: f32 = 127.0;
/// The values one grid row spans.
const ROW_SPAN: u8 = 128 / GRID_HEIGHT as u8;
/// The value of a wave on its middle line.
const MIDDLE: u8 = 64;
/// The value of a column that shows nothing of a wave.
const NO_WAVE: u8 = u8::MAX;

/// What sets one listening behavior apart from the others.
pub trait Listener: Clone + std::fmt::Debug + PartialEq {
    const FORM: HeardForm;
    /// The color of a tile that stays lit.
    const HELD: [u8; 3];
}

macro_rules! listeners {
    ($($name:ident: $form:ident, $held:ident;)*) => {
        $(
            #[derive(Clone, Debug, PartialEq)]
            pub struct $name;

            impl Listener for $name {
                const FORM: HeardForm = HeardForm::$form;
                const HELD: [u8; 3] = $held;
            }
        )*
    };
}

listeners! {
    Spectrum: Bands, MAGENTA;
    Volumes: Volumes, GREEN;
    Waveform: Wave, BLUE;
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(bound = "", default)]
pub struct ListeningState<L: Listener> {
    /// What each column shows, 0..=127.
    #[serde(skip)]
    pub values: [u8; GRID_WIDTH],
    /// The columns a press moved, which the step to come leaves where they are.
    #[serde(skip)]
    pub pressed: [bool; GRID_WIDTH],
    #[serde(skip)]
    pub trigger_types: Vec<TileTriggerType>,
    #[serde(skip)]
    listener: PhantomData<L>,
}

impl<L: Listener> Default for ListeningState<L> {
    fn default() -> Self {
        Self {
            values: shown(L::FORM, L::FORM.silence()),
            pressed: [false; GRID_WIDTH],
            trigger_types: vec![TileTriggerType::None; TILE_COUNT],
            listener: PhantomData,
        }
    }
}

impl<L: Listener> BehaviorWorld for ListeningState<L> {
    fn init(_config: Value) -> Result<Self, String> {
        Ok(Self::default())
    }

    /// Nothing is saved: a loaded layer starts in silence and hears the sound at its next step.
    fn restore(data: Value) -> Result<Self, String> {
        Self::init(data)
    }

    fn hears() -> Option<HeardForm> {
        Some(L::FORM)
    }

    fn listens_from_start() -> bool {
        true
    }

    fn draws_random_numbers() -> bool {
        false
    }

    /// A press moves its column to the pressed tile.
    fn on_input(state: Self, input: DeviceInput, _context: &mut BehaviorContext) -> Self {
        let DeviceInput::GridPress { x, y } = input else {
            return state;
        };
        if x >= GRID_WIDTH || y >= GRID_HEIGHT {
            return state;
        }
        let mut values = state.values;
        values[x] = value_reaching(L::FORM, y);
        let mut next = state.showing(values);
        next.pressed[x] = true;
        next.trigger_types[grid_index(x, y)] = TileTriggerType::Activate;
        next
    }

    fn on_tick(state: Self, context: &mut BehaviorContext) -> Self {
        let mut values = shown(L::FORM, context.heard);
        for (column, value) in values.iter_mut().enumerate() {
            if state.pressed[column] {
                *value = state.values[column];
            }
        }
        let mut next = state.showing(values);
        next.pressed = [false; GRID_WIDTH];
        next
    }

    fn render_model(state: &Self) -> BehaviorRenderModel {
        let mut intensities = default_intensities();
        for (column, value) in state.values.into_iter().enumerate() {
            let intensity = value_intensity(L::FORM, value);
            for y in 0..GRID_HEIGHT {
                intensities[grid_index(column, y)] = intensity;
            }
        }
        BehaviorRenderModel {
            tiles: state.tiles(),
            palette: BehaviorRenderPalette {
                active: WHITE,
                inactive: BLACK,
                stable: L::HELD,
            },
            trigger_types: Some(state.trigger_types.clone()),
            tile_colors: None,
            tile_intensities: Some(intensities),
        }
    }

    fn forget_presses_ahead(state: &mut Self) {
        state.pressed = [false; GRID_WIDTH];
    }
}

impl<L: Listener> ListeningState<L> {
    fn tiles(&self) -> Vec<bool> {
        let mut tiles = vec![false; TILE_COUNT];
        for (column, value) in self.values.into_iter().enumerate() {
            for y in 0..GRID_HEIGHT {
                tiles[grid_index(column, y)] = lights(L::FORM, value, y as u8);
            }
        }
        tiles
    }

    fn showing(&self, values: [u8; GRID_WIDTH]) -> Self {
        let mut next = Self {
            values,
            ..self.clone()
        };
        next.trigger_types = trigger_types_from_tiles(&self.tiles(), &next.tiles());
        next
    }
}

/// What the columns show of `heard`: a wave that swings nowhere is silence, and as dark as the bars
/// are then.
fn shown(form: HeardForm, heard: [u8; GRID_WIDTH]) -> [u8; GRID_WIDTH] {
    let flat = heard.iter().all(|value| value.abs_diff(MIDDLE) <= 1);
    if form == HeardForm::Wave && flat {
        [NO_WAVE; GRID_WIDTH]
    } else {
        heard
    }
}

/// Whether `value` lights the tile in row `y` of its column: every tile up to a bar's top, the one
/// tile a wave passes through.
fn lights(form: HeardForm, value: u8, y: u8) -> bool {
    match form {
        HeardForm::Volumes | HeardForm::Bands => value > y * ROW_SPAN,
        HeardForm::Wave => value / ROW_SPAN == y,
    }
}

/// The value that moves a column to the tile in row `y`.
fn value_reaching(form: HeardForm, y: usize) -> u8 {
    let row = y as u8 * ROW_SPAN;
    match form {
        HeardForm::Volumes | HeardForm::Bands => row + ROW_SPAN - 1,
        HeardForm::Wave => row + ROW_SPAN / 2,
    }
}

/// A bar plays as hard as its column is loud, a wave as hard as it swings away from the middle; a dark
/// column of either goes out as softly as can be.
fn value_intensity(form: HeardForm, value: u8) -> u8 {
    match form {
        HeardForm::Volumes | HeardForm::Bands => strength_intensity(f32::from(value), FULL),
        HeardForm::Wave if value == NO_WAVE => strength_intensity(0.0, FULL),
        HeardForm::Wave => {
            strength_intensity(f32::from(value.abs_diff(MIDDLE)), f32::from(MIDDLE - 1))
        }
    }
}

#[cfg(test)]
mod tests;
