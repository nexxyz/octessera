use std::collections::HashMap;

pub use super::platform_action::{FactoryLoadKind, PlatformAction};
pub use super::types_config::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NativeMenuAction {
    /// A Build row's action, which runs on the active layer.
    BehaviorAction(String),
    /// A bound click (Aux or Faders tile) that runs on its own layer whichever is active.
    LayerBehaviorAction {
        layer_index: usize,
        action_type: String,
    },
    SelectBehavior(String),
    SelectLayerBehavior {
        layer_index: usize,
        behavior_id: String,
    },
    SelectNoteSet {
        layer_index: usize,
        note_set_id: String,
    },
    NavigateBack,
    PlatformEffect(PlatformAction),
    SetParamBinding {
        target: String,
        binding: NativeParamBindingSpec,
    },
    ClearParamBinding {
        target: String,
    },
    SetAuxClick {
        index: usize,
        action: Option<Box<NativeMenuAction>>,
    },
    SetShiftAuxClick {
        index: usize,
        action: Option<Box<NativeMenuAction>>,
    },
    /// Picks the plain or Shift action of the Play Faders Tile Map.
    SetFaderTileAction {
        shifted: bool,
        action: Option<Box<NativeMenuAction>>,
    },
    CloneInstrument {
        index: usize,
    },
    ResetInstrument {
        index: usize,
    },
    /// The Build menu's Restart Layer, which starts the active layer's world over.
    RestartActiveLayer,
    /// A bound Restart Layer (Aux or Faders tile) that starts its own layer's world over whichever
    /// is active.
    RestartLayer {
        layer_index: usize,
    },
    /// A typed slot's Defaults row: its active type takes its defaults back. Never bound.
    TypeDefaults(TypedSlot),
}

/// A slot that holds one type at a time and remembers each type's values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TypedSlot {
    Instrument(usize),
    /// Bus `bus`'s FX slot `slot`, both from 0.
    BusFx {
        bus: usize,
        slot: usize,
    },
    MasterFx(usize),
    PlayFx,
    Behavior(usize),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NativeParamBindingSpec {
    pub key: String,
    pub label: Option<String>,
    pub kind: String,
    pub min: Option<i32>,
    pub max: Option<i32>,
    pub step: Option<i32>,
    pub user_min: Option<i32>,
    pub user_max: Option<i32>,
    pub options: Vec<String>,
    pub invert: bool,
}

/// How an encoder detent moves a numeric value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NumberCurve {
    #[default]
    Linear,
    /// Milliseconds (`units_per_ms` value units each): finer steps for short times.
    Time { units_per_ms: i32 },
    /// Frequencies, rates and Q: each detent moves by a fixed ratio.
    Ratio,
    /// Decay and feedback amounts, whose tails lengthen as the value nears `ceiling`: each
    /// detent moves the distance to the ceiling by a fixed ratio.
    TowardsCeiling { ceiling: i32 },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NativeMenuValue {
    Group,
    Enum {
        options: Vec<String>,
        selected: usize,
    },
    Number {
        value: i32,
        min: i32,
        max: i32,
        step: i32,
        curve: NumberCurve,
    },
    Bool {
        value: bool,
    },
    Text {
        value: String,
        max_len: usize,
        cursor: usize,
    },
    Action(NativeMenuAction),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NativeMenuItem {
    pub label: String,
    pub breadcrumb: Option<String>,
    pub key: Option<String>,
    pub value: NativeMenuValue,
    pub children: Vec<NativeMenuItem>,
    pub pick: NativeMenuPick,
}

/// An item's part in picking a value from a list, or the pick that shows it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NativeMenuPick {
    #[default]
    None,
    /// Opens a list to pick from; its pages use the list layout.
    List,
    /// Opens a list like `List` and shows the value picked from it: `Label: value >`. A group
    /// or action carries the value in its label, after the first `": "`.
    Value,
    /// The list entry picked now, or the folder that holds it.
    Active,
    /// A row shown while the rows beside it hold what it names.
    ShownWhile(platform_core::ShownWhile),
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct NativeMenuState {
    pub stack: Vec<usize>,
    pub cursor: usize,
    pub editing: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NativeMenuSnapshot {
    pub path: String,
    pub section_color: u16,
    pub lines: Vec<String>,
    pub colors: Vec<u16>,
    pub bar_values: Vec<Option<NativeMenuBarValue>>,
    pub scroll: Option<NativeMenuScrollMetadata>,
    pub line_keys: Vec<Option<String>>,
    pub line_actions: Vec<Option<NativeMenuAction>>,
    pub full_lines: Vec<Option<String>>,
    pub rows: Vec<Option<NativeMenuRow>>,
    pub selected_row: Option<usize>,
    pub selected_action: Option<NativeMenuAction>,
    /// The page is a list opened to pick from: no Aux cap gutter.
    pub list: bool,
}

/// One menu item as one body row, split into the parts the OLED draws.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NativeMenuRow {
    pub kind: NativeMenuRowKind,
    pub label: String,
    pub value: String,
    /// Byte index of the edit cursor in `value` (text entry uses an ASCII charset), only for
    /// a text row being edited.
    pub text_cursor: Option<usize>,
    /// The list entry picked now, or the folder that holds it.
    pub active: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NativeMenuRowKind {
    Value,
    Group,
    Action,
    /// A file or folder of the sample browser.
    Entry,
    /// A value picked from the list the row opens: `Label: value >`.
    Picker,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NativeMenuScrollMetadata {
    pub scroll_offset: usize,
    pub total_rows: usize,
    pub visible_rows: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NativeMenuBarValue {
    pub frac_pct: u8,
    pub style: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct NativeMenuHelpTarget {
    pub path: String,
    pub key: String,
    pub kind: String,
    pub label: String,
    pub board: HelpBoard,
}

/// Where the help is read: a board has its own text for menu rows about its USB ports.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum HelpBoard {
    #[default]
    Desktop,
    Raspberry,
    Orange,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NativeMenuModel {
    pub root: super::model_key_paths::MenuTree,
    pub state: NativeMenuState,
    pub numeric_display_mode: String,
    pub help_board: HelpBoard,
    /// The whole BPM an external clock brings, shown in brackets on the BPM row.
    pub incoming_bpm: Option<u16>,
    pub navigation_memory: HashMap<String, usize>,
    /// The bindable parameters every parameter picker lists, kept once without a target.
    pub(super) parameter_tree: Vec<NativeMenuItem>,
    /// The target of the parameter picker whose list is open: the one on the menu path.
    pub(super) open_picker: Option<String>,
    #[cfg(any(test, feature = "test-support"))]
    pub(crate) rebuild_count: usize,
}
