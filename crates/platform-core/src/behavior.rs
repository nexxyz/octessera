use crate::grid::{GRID_HEIGHT, GRID_WIDTH};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TileTriggerType {
    Activate,
    Stable,
    Deactivate,
    None,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GridInteraction {
    Paint,
    Momentary,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum DeviceInput {
    EncoderTurn {
        delta: i8,
        #[serde(default)]
        id: Option<String>,
    },
    EncoderPress {
        #[serde(default)]
        id: Option<String>,
    },
    EncoderRelease {
        #[serde(default)]
        id: Option<String>,
    },
    ButtonA {
        #[serde(default)]
        pressed: Option<bool>,
    },
    ButtonS {
        #[serde(default)]
        pressed: Option<bool>,
    },
    ButtonShift {
        #[serde(default)]
        pressed: Option<bool>,
    },
    ButtonFn {
        #[serde(default)]
        pressed: Option<bool>,
    },
    ButtonCombinedModifier {
        #[serde(default)]
        pressed: Option<bool>,
    },
    GridPress {
        x: usize,
        y: usize,
    },
    GridRelease {
        x: usize,
        y: usize,
    },
    BehaviorAction(BehaviorActionInput),
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BehaviorActionInput {
    #[serde(rename = "actionType")]
    pub action_type: String,
}

/// Where the transport is inside the layer's current step when an input arrives.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StepPhase {
    /// The transport is stopped or paused, and the layer waits on a step.
    #[default]
    Stopped,
    /// The transport plays, but the layer's behavior is paused.
    Paused,
    FirstHalf,
    SecondHalf,
}

impl StepPhase {
    /// Whether no step comes by itself, for the transport or for the layer's behavior.
    pub fn stands_still(self) -> bool {
        matches!(self, Self::Stopped | Self::Paused)
    }
}

/// What a behavior that listens to the sound wants to hear at each of its steps, always as eight
/// values from 0 to 127. Whose sound it is the behavior never learns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeardForm {
    /// How loud each of eight sources got since the last step.
    Volumes,
    /// How loud each of eight frequency bands got since the last step, the lowest first.
    Bands,
    /// Eight points of a waveform from left to right, 64 on its middle line.
    Wave,
}

impl HeardForm {
    /// What it hears while nothing sounds.
    pub fn silence(self) -> [u8; GRID_WIDTH] {
        match self {
            Self::Volumes | Self::Bands => [0; GRID_WIDTH],
            Self::Wave => [64; GRID_WIDTH],
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BehaviorContext {
    pub step_phase: StepPhase,
    /// How hard the press that arrives was played, 0..127; None for a finger's, which leaves the
    /// tile the intensity its behavior gives it.
    pub press_intensity: Option<u8>,
    /// At a step, what the layer hears in the form the behavior asked for; see `HeardForm`.
    pub heard: [u8; GRID_WIDTH],
    /// At a step, the tiles before the first input since the last one; None when no input came.
    pub before_inputs: Option<Vec<bool>>,
    /// The tiles the behavior plays live, as (x, y, down); see `play_tile`.
    pub live_tiles: Vec<(usize, usize, bool)>,
    /// The tiles whose note is over, as (x, y); see `end_tile`.
    pub ended_tiles: Vec<(usize, usize)>,
}

impl BehaviorContext {
    pub fn new() -> Self {
        Self::default()
    }

    /// The live avenue, any behavior's way to play a tile at once from an input:
    /// with `down` the tile's key goes down on its layer's Tile On instrument now, if Tile On plays
    /// a note, with the layer's pitch mapping, velocity and modulation, and its Arp and its Delay
    /// Stamp's Retrig play while it is down; with `down` false it goes up again, which nothing else
    /// does when a finger lets go of the tile. It skips Trigger Prob and the stamp's Delay, and the
    /// runner needs nothing else from the behavior.
    pub fn play_tile(&mut self, x: usize, y: usize, down: bool) {
        self.live_tiles.push((x, y, down));
    }

    /// Tile Off for the tile's last note, said before a press that starts a new one on it. It plays
    /// ahead of the press if no step has played it yet. Unlike a `play_tile` up, it lets go of no
    /// key held on the tile.
    pub fn end_tile(&mut self, x: usize, y: usize) {
        self.ended_tiles.push((x, y));
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BehaviorRenderModel {
    pub tiles: Vec<bool>,
    #[serde(default)]
    pub palette: BehaviorRenderPalette,
    #[serde(default)]
    pub trigger_types: Option<Vec<TileTriggerType>>,
    /// Per-tile colors for lit tiles, in place of the palette's trigger colors, for behaviors
    /// whose things each keep their own color.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tile_colors: Option<Vec<[u8; 3]>>,
    /// Per-tile intensities 0..127, by tile index, for behaviors whose things play some tiles
    /// harder than others; None plays every tile at the default intensity.
    #[serde(skip)]
    pub tile_intensities: Option<[u8; GRID_WIDTH * GRID_HEIGHT]>,
}

/// The intensity a tile plays at when its behavior gives it none: the velocity every step played
/// at before tiles had an intensity.
pub const DEFAULT_TILE_INTENSITY: u8 = 96;

pub(crate) fn default_tile_intensity() -> u8 {
    DEFAULT_TILE_INTENSITY
}

impl BehaviorRenderModel {
    /// The intensity tile `(x, y)` plays at now.
    pub fn tile_intensity(&self, x: usize, y: usize) -> u8 {
        self.tile_intensities
            .as_ref()
            .and_then(|intensities| intensities.get(crate::grid::grid_index(x, y)).copied())
            .unwrap_or(DEFAULT_TILE_INTENSITY)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BehaviorRenderPalette {
    pub active: [u8; 3],
    pub inactive: [u8; 3],
    pub stable: [u8; 3],
}

impl Default for BehaviorRenderPalette {
    fn default() -> Self {
        Self {
            active: crate::palette::DEFAULT_BEHAVIOR_ACTIVE,
            inactive: crate::palette::DEFAULT_BEHAVIOR_INACTIVE,
            stable: crate::palette::DEFAULT_BEHAVIOR_STABLE,
        }
    }
}

/// What a behavior says of an action it just ran.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActionAnswer {
    pub toast: &'static str,
    /// The setting the action turned, by its saved key, and its new value. A bound click's label
    /// can't tell that value, so the click leaves the toast up; any other answer it toasts over.
    /// The runtime keeps it with the layer's settings and looks for no other the action turned.
    pub turned: Option<(&'static str, &'static str)>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BehaviorConfigItem {
    pub key: String,
    pub label: String,
    #[serde(rename = "type")]
    pub item_type: BehaviorConfigItemType,
    #[serde(default)]
    pub min: Option<i32>,
    #[serde(default)]
    pub max: Option<i32>,
    #[serde(default)]
    pub step: Option<i32>,
    #[serde(default)]
    pub options: Option<Vec<String>>,
    /// The number names one of several things, a page or a pattern, rather than measuring one, so
    /// nothing lies between two of its values.
    #[serde(skip)]
    pub names_one: bool,
    /// What the other settings must hold for this row to be in effect; the menu hides it
    /// otherwise, and it keeps its value, bindings and place in saves.
    #[serde(skip)]
    pub shown_while: Option<ShownWhile>,
    /// The question an action asks before it runs, wherever it is pressed.
    #[serde(skip)]
    pub asks_first: Option<&'static str>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShownWhile {
    /// The enum setting `field` picks `option`.
    Picked {
        field: &'static str,
        option: &'static str,
    },
    /// The enum setting `field` picks anything but `option`.
    PickedOther {
        field: &'static str,
        option: &'static str,
    },
    /// The switch `0` is on.
    On(&'static str),
    /// Every number setting of one of these `groups` is above `limit`.
    AnyAbove {
        limit: i32,
        groups: &'static [&'static [&'static str]],
    },
    /// The number setting `field` is below `limit`.
    Below { field: &'static str, limit: i32 },
    /// The target picker right above holds a target.
    TargetPicked,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BehaviorConfigItemType {
    Number,
    Bool,
    Enum,
    Action,
}
