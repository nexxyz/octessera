/// Keys by physical position. `Aux { encoder, slot }` slots are turn `-1`, click, turn `+1`;
/// `Grid { column, row }` rows count keyboard rows from the bottom (row 0 = `C`..`/`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum KeyboardKey {
    Left,
    Up,
    Right,
    Down,
    Enter,
    KeypadEnter,
    Backspace,
    Escape,
    Space,
    LeftShift,
    RightShift,
    LeftControl,
    RightControl,
    LeftAlt,
    Aux { encoder: u8, slot: u8 },
    Grid { column: u8, row: u8 },
}

pub(crate) const AUX_ENCODERS: u8 = 3;
pub(crate) const GRID_KEY_COLUMNS: u8 = 8;
pub(crate) const GRID_KEY_ROWS: u8 = 4;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum KeyboardInput {
    EncoderTurn { id: &'static str, delta: i8 },
    EncoderPress { id: &'static str },
    EncoderRelease { id: &'static str },
    ButtonA(bool),
    ButtonS(bool),
    ButtonShift(bool),
    ButtonFn(bool),
    Grid { x: u8, y: u8, pressed: bool },
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
struct Held {
    keys: u16,
    grid_plain: u32,
    grid_alt: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct PreparedKeyInput {
    pub(crate) input: Option<KeyboardInput>,
    held: Held,
}

#[derive(Default)]
pub(crate) struct KeyboardState {
    held: Held,
}

impl KeyboardState {
    pub(crate) fn prepare(&self, key: KeyboardKey, value: i32) -> Option<PreparedKeyInput> {
        let (input, held) = match key {
            KeyboardKey::Grid { column, row } => self.prepare_grid(column, row, value),
            _ => self.prepare_control(key, value),
        };
        (input.is_some() || held != self.held).then_some(PreparedKeyInput { input, held })
    }

    fn prepare_control(&self, key: KeyboardKey, value: i32) -> (Option<KeyboardInput>, Held) {
        let bit = key_bit(key);
        let keys = match (bit, value) {
            (0, _) => self.held.keys,
            (_, 1) => self.held.keys | bit,
            (_, 0) => self.held.keys & !bit,
            _ => self.held.keys,
        };
        let input = match map_key_event(key, value) {
            Some(KeyboardInput::EncoderPress { id }) => {
                (self.held.keys & click_keys(id) == 0).then_some(KeyboardInput::EncoderPress { id })
            }
            None if value == 0 && self.held.keys & bit != 0 => match map_key_event(key, 1) {
                Some(KeyboardInput::EncoderPress { id }) if keys & click_keys(id) == 0 => {
                    Some(KeyboardInput::EncoderRelease { id })
                }
                _ => None,
            },
            Some(action @ KeyboardInput::EncoderTurn { .. }) => Some(action),
            Some(action @ KeyboardInput::ButtonA(pressed))
            | Some(action @ KeyboardInput::ButtonS(pressed))
            | Some(action @ KeyboardInput::ButtonShift(pressed))
            | Some(action @ KeyboardInput::ButtonFn(pressed)) => {
                let button = button_keys(action);
                let was_held = self.held.keys & button != 0;
                let remains_held = keys & button != 0;
                (pressed && !was_held || !pressed && was_held && !remains_held).then_some(action)
            }
            Some(KeyboardInput::Grid { .. } | KeyboardInput::EncoderRelease { .. }) | None => None,
        };
        (input, Held { keys, ..self.held })
    }

    fn prepare_grid(&self, column: u8, row: u8, value: i32) -> (Option<KeyboardInput>, Held) {
        let bit = 1_u32 << (row * GRID_KEY_COLUMNS + column);
        let mut held = self.held;
        let input = match value {
            1 if (held.grid_plain | held.grid_alt) & bit == 0 => {
                let alt = held.keys & key_bit(KeyboardKey::LeftAlt) != 0;
                if alt {
                    held.grid_alt |= bit;
                } else {
                    held.grid_plain |= bit;
                }
                Some(grid_input(column, row, alt, true))
            }
            0 if held.grid_plain & bit != 0 => {
                held.grid_plain &= !bit;
                Some(grid_input(column, row, false, false))
            }
            0 if held.grid_alt & bit != 0 => {
                held.grid_alt &= !bit;
                Some(grid_input(column, row, true, false))
            }
            _ => None,
        };
        (input, held)
    }

    pub(crate) fn commit(&mut self, prepared: PreparedKeyInput) {
        self.held = prepared.held;
    }

    pub(crate) fn held_releases(&self) -> Vec<KeyboardInput> {
        let mut releases = Vec::new();
        for (mask, alt) in [(self.held.grid_plain, false), (self.held.grid_alt, true)] {
            for index in 0..GRID_KEY_COLUMNS * GRID_KEY_ROWS {
                if mask & (1 << index) != 0 {
                    let (column, row) = (index % GRID_KEY_COLUMNS, index / GRID_KEY_COLUMNS);
                    releases.push(grid_input(column, row, alt, false));
                }
            }
        }
        releases.extend(
            [
                "encoder_main",
                "encoder_aux_1",
                "encoder_aux_2",
                "encoder_aux_3",
            ]
            .into_iter()
            .filter(|id| self.held.keys & click_keys(id) != 0)
            .map(|id| KeyboardInput::EncoderRelease { id }),
        );
        releases.extend(
            [
                KeyboardInput::ButtonA(false),
                KeyboardInput::ButtonS(false),
                KeyboardInput::ButtonShift(false),
                KeyboardInput::ButtonFn(false),
            ]
            .into_iter()
            .filter(|release| self.held.keys & button_keys(*release) != 0),
        );
        releases
    }

    pub(crate) fn clear(&mut self) {
        self.held = Held::default();
    }
}

fn grid_input(column: u8, row: u8, alt: bool, pressed: bool) -> KeyboardInput {
    KeyboardInput::Grid {
        x: column,
        y: if alt { row + GRID_KEY_ROWS } else { row },
        pressed,
    }
}

/// Stateless mapping of every key except the grid, whose tile depends on the held Alt key.
pub(crate) fn map_key_event(key: KeyboardKey, value: i32) -> Option<KeyboardInput> {
    encoder_turn(key, value)
        .or_else(|| encoder_click(key, value))
        .or_else(|| button_edge(key, value))
}

fn aux_id(encoder: u8) -> &'static str {
    match encoder {
        1 => "encoder_aux_1",
        2 => "encoder_aux_2",
        _ => "encoder_aux_3",
    }
}

fn encoder_turn(key: KeyboardKey, value: i32) -> Option<KeyboardInput> {
    if !matches!(value, 1 | 2) {
        return None;
    }
    let (id, delta) = match key {
        KeyboardKey::Left | KeyboardKey::Up => ("encoder_main", -1),
        KeyboardKey::Right | KeyboardKey::Down => ("encoder_main", 1),
        KeyboardKey::Aux { encoder, slot: 0 } => (aux_id(encoder), -1),
        KeyboardKey::Aux { encoder, slot: 2 } => (aux_id(encoder), 1),
        _ => return None,
    };
    Some(KeyboardInput::EncoderTurn { id, delta })
}

fn encoder_click(key: KeyboardKey, value: i32) -> Option<KeyboardInput> {
    if value != 1 {
        return None;
    }
    let id = match key {
        KeyboardKey::Enter | KeyboardKey::KeypadEnter => "encoder_main",
        KeyboardKey::Aux { encoder, slot: 1 } => aux_id(encoder),
        _ => return None,
    };
    Some(KeyboardInput::EncoderPress { id })
}

fn button_edge(key: KeyboardKey, value: i32) -> Option<KeyboardInput> {
    let pressed = match value {
        1 => true,
        0 => false,
        _ => return None,
    };
    match key {
        KeyboardKey::Backspace | KeyboardKey::Escape => Some(KeyboardInput::ButtonA(pressed)),
        KeyboardKey::Space => Some(KeyboardInput::ButtonS(pressed)),
        KeyboardKey::LeftShift | KeyboardKey::RightShift => {
            Some(KeyboardInput::ButtonShift(pressed))
        }
        KeyboardKey::LeftControl | KeyboardKey::RightControl => {
            Some(KeyboardInput::ButtonFn(pressed))
        }
        _ => None,
    }
}

const BUTTON_A_KEYS: u16 = key_bit(KeyboardKey::Backspace) | key_bit(KeyboardKey::Escape);
const BUTTON_S_KEYS: u16 = key_bit(KeyboardKey::Space);
const SHIFT_KEYS: u16 = key_bit(KeyboardKey::LeftShift) | key_bit(KeyboardKey::RightShift);
const FN_KEYS: u16 = key_bit(KeyboardKey::LeftControl) | key_bit(KeyboardKey::RightControl);

/// The held-key bits of every key that drives a button input; a button stays held while one is.
fn button_keys(input: KeyboardInput) -> u16 {
    match input {
        KeyboardInput::ButtonA(_) => BUTTON_A_KEYS,
        KeyboardInput::ButtonS(_) => BUTTON_S_KEYS,
        KeyboardInput::ButtonShift(_) => SHIFT_KEYS,
        KeyboardInput::ButtonFn(_) => FN_KEYS,
        _ => 0,
    }
}

/// The held-key bits of every key that clicks an encoder; it stays clicked while one is down.
fn click_keys(id: &str) -> u16 {
    match id {
        "encoder_aux_1" => key_bit(KeyboardKey::Aux {
            encoder: 1,
            slot: 1,
        }),
        "encoder_aux_2" => key_bit(KeyboardKey::Aux {
            encoder: 2,
            slot: 1,
        }),
        "encoder_aux_3" => key_bit(KeyboardKey::Aux {
            encoder: 3,
            slot: 1,
        }),
        _ => key_bit(KeyboardKey::Enter) | key_bit(KeyboardKey::KeypadEnter),
    }
}

const fn key_bit(key: KeyboardKey) -> u16 {
    match key {
        KeyboardKey::Backspace => 1 << 0,
        KeyboardKey::Escape => 1 << 1,
        KeyboardKey::Space => 1 << 2,
        KeyboardKey::LeftShift => 1 << 3,
        KeyboardKey::RightShift => 1 << 4,
        KeyboardKey::LeftControl => 1 << 5,
        KeyboardKey::RightControl => 1 << 6,
        KeyboardKey::Aux { encoder, slot: 1 } => 1 << (6 + encoder),
        KeyboardKey::LeftAlt => 1 << 10,
        KeyboardKey::Enter => 1 << 11,
        KeyboardKey::KeypadEnter => 1 << 12,
        _ => 0,
    }
}
