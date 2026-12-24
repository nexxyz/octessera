//! The runs the golden files record: every behavior that runs on its own at its defaults, Life
//! spawning and with a glider, each such behavior once per menu option at a value other than its
//! default, each one firing all its actions, and tap scripts that play, record and draw on Keys,
//! Looper and Sequencer, whose levels a held tile also turns. Option and action blocks follow
//! behavior and menu order, so adding, removing or moving a menu item shifts every later block in
//! the golden files.
use crate::behavior::{
    BehaviorActionInput, BehaviorConfigItem, BehaviorConfigItemType, DeviceInput, StepPhase,
};
use crate::behaviors::{get_native_behavior, list_native_behavior_ids, NativeBehavior};
use serde_json::{json, Map, Value};

use super::TICKS;

const PLAY_FAMILY: &[&str] = &["none", "keys", "looper", "sequencer"];
/// Before these ticks a tile goes down, and before the next one it comes up again.
const TAPS: [(usize, (usize, usize)); 2] = [(8, (3, 4)), (24, (6, 1))];
/// The tick before which a behavior fires its first action, and the ticks between its actions.
const FIRST_ACTION: usize = 40;
const ACTION_SPACING: usize = 12;
/// Life gets a new glider this often; with the taps, every tick of the run has a live cell.
const GLIDER_SPACING: usize = 10;
/// Options whose value halfway up changes nothing within the run: caps above what it reaches,
/// a lifetime longer than it, a reseed floor it never drops under, and a bias whose rolls pick
/// the same tiles.
const OPTION_VALUES: [(&str, &str, i64); 6] = [
    ("ant", "maxAnts", 2),
    ("bounce", "maxBalls", 2),
    ("bubbles", "maxBubbles", 3),
    ("crystal_growth", "cellLife", 24),
    ("forest_fire", "reseedThresholdPct", 100),
    ("vines", "lightBiasPct", 0),
];

/// An input that arrives before `tick`, at `phase` of the step.
pub(super) type Step = (usize, StepPhase, DeviceInput);

/// Whether a block records a hash per tick and two full frames, or one hash per 16 ticks.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Detail {
    Full,
    Compact,
}

pub(super) struct Case {
    pub(super) label: String,
    pub(super) behavior: NativeBehavior,
    pub(super) config: Value,
    pub(super) script: Vec<Step>,
    pub(super) detail: Detail,
}

fn case(label: String, id: &str, config: Value, script: Vec<Step>, detail: Detail) -> Case {
    Case {
        label,
        behavior: get_native_behavior(id).unwrap(),
        config,
        script,
        detail,
    }
}

fn press(tick: usize, phase: StepPhase, (x, y): (usize, usize)) -> Step {
    (tick, phase, DeviceInput::GridPress { x, y })
}

fn release(tick: usize, phase: StepPhase, (x, y): (usize, usize)) -> Step {
    (tick, phase, DeviceInput::GridRelease { x, y })
}

fn action(tick: usize, action_type: &str) -> Step {
    let input = BehaviorActionInput {
        action_type: action_type.into(),
    };
    (tick, StepPhase::Stopped, DeviceInput::BehaviorAction(input))
}

fn taps() -> Vec<Step> {
    TAPS.iter()
        .flat_map(|(tick, tile)| {
            [
                press(*tick, StepPhase::Stopped, *tile),
                release(tick + 1, StepPhase::Stopped, *tile),
            ]
        })
        .collect()
}

/// Life at its defaults goes still within a few ticks, so its options run with spawning on.
fn life_spawning() -> Map<String, Value> {
    let spawning =
        json!({"randomCellsPerTick": 3, "randomTickInterval": 4, "gliderSpawnInterval": 16});
    spawning.as_object().unwrap().clone()
}

fn base_config(id: &str) -> Map<String, Value> {
    if id == "life" {
        life_spawning()
    } else {
        Map::new()
    }
}

fn with(mut config: Map<String, Value>, key: &str, value: Value) -> Value {
    config.insert(key.into(), value);
    Value::Object(config)
}

/// The values other than its default an option runs at: every other enum choice, and for a
/// number one about halfway from its default to its maximum, or to its minimum from the maximum,
/// or its value in `OPTION_VALUES`.
fn option_values(id: &str, item: &BehaviorConfigItem, default: Option<&Value>) -> Vec<Value> {
    if let Some((_, _, value)) = OPTION_VALUES
        .iter()
        .find(|(behavior, key, _)| *behavior == id && *key == item.key)
    {
        return vec![json!(value)];
    }
    match item.item_type {
        BehaviorConfigItemType::Number => {
            let (min, max) = (i64::from(item.min.unwrap()), i64::from(item.max.unwrap()));
            let step = i64::from(item.step.unwrap_or(1).max(1));
            let value = default.and_then(Value::as_i64).unwrap_or((min + max) / 2);
            let distance = |span: i64| (span / 2 / step).max(1) * step;
            let other = if value < max {
                value + distance(max - value)
            } else {
                value - distance(value - min)
            };
            vec![json!(other)]
        }
        BehaviorConfigItemType::Bool => vec![json!(!default.and_then(Value::as_bool).unwrap())],
        BehaviorConfigItemType::Enum => item
            .options
            .iter()
            .flatten()
            .map(|option| json!(option))
            .filter(|option| Some(option) != default)
            .collect(),
        BehaviorConfigItemType::Action => Vec::new(),
    }
}

fn own_world_ids() -> impl Iterator<Item = &'static str> {
    list_native_behavior_ids()
        .iter()
        .copied()
        .filter(|id| !PLAY_FAMILY.contains(id))
}

fn menu(id: &str) -> (Vec<BehaviorConfigItem>, Value) {
    let behavior = get_native_behavior(id).unwrap();
    let state = behavior.init(Value::Null).unwrap();
    let menu = behavior.config_menu(&state).unwrap().unwrap_or_default();
    (menu, behavior.serialize(&state).unwrap())
}

/// The taps, then each of the behavior's actions in menu order.
fn taps_and_actions(menu: &[BehaviorConfigItem]) -> Vec<Step> {
    let mut script = taps();
    let actions = menu
        .iter()
        .filter(|item| item.item_type == BehaviorConfigItemType::Action);
    for (index, item) in actions.enumerate() {
        script.push(action(FIRST_ACTION + index * ACTION_SPACING, &item.key));
    }
    script
}

/// Each option at its other values, with the behavior's actions, which an option such as a cap
/// or a wall's new rows may only show through within the run.
fn option_cases(id: &'static str) -> Vec<Case> {
    let (menu, saved) = menu(id);
    let mut cases = Vec::new();
    for item in &menu {
        for value in option_values(id, item, saved.get(&item.key)) {
            let label = format!("{id} {}={value}", item.key);
            let config = with(base_config(id), &item.key, value);
            let script = taps_and_actions(&menu);
            cases.push(case(label, id, config, script, Detail::Compact));
        }
    }
    cases
}

/// An option block's run at its behavior's base config, with the same script.
pub(super) fn base_of(case: &Case) -> Case {
    let id = case.label.split(' ').next().unwrap();
    Case {
        label: format!("{id} base"),
        behavior: case.behavior,
        config: Value::Object(base_config(id)),
        script: case.script.clone(),
        detail: case.detail,
    }
}

fn action_case(id: &'static str) -> Option<Case> {
    let (menu, _) = menu(id);
    let script = taps_and_actions(&menu);
    (script.len() > taps().len()).then(|| {
        let config = Value::Object(base_config(id));
        case(format!("{id} actions"), id, config, script, Detail::Compact)
    })
}

/// Two keys down together and apart, one held across many steps.
fn keys_script() -> Vec<Step> {
    use StepPhase::{FirstHalf, SecondHalf};
    vec![
        press(2, FirstHalf, (2, 3)),
        press(3, SecondHalf, (5, 7)),
        release(5, FirstHalf, (2, 3)),
        release(9, SecondHalf, (5, 7)),
        press(12, FirstHalf, (0, 0)),
        release(12, SecondHalf, (0, 0)),
        press(20, FirstHalf, (7, 4)),
        release(40, FirstHalf, (7, 4)),
        press(60, SecondHalf, (4, 1)),
        press(61, FirstHalf, (4, 2)),
        release(62, FirstHalf, (4, 1)),
        release(62, SecondHalf, (4, 2)),
        press(80, FirstHalf, (6, 6)),
        release(90, SecondHalf, (6, 6)),
    ]
}

/// Records notes on and across step halves, punches out to play one over the loop, punches
/// back in while a tile is down, then clears the loop and records one more note.
fn looper_script() -> Vec<Step> {
    use StepPhase::{FirstHalf, SecondHalf, Stopped};
    vec![
        press(2, FirstHalf, (1, 2)),
        release(3, SecondHalf, (1, 2)),
        press(5, Stopped, (4, 4)),
        release(6, FirstHalf, (4, 4)),
        press(9, SecondHalf, (6, 0)),
        release(12, FirstHalf, (6, 0)),
        press(13, FirstHalf, (3, 3)),
        release(13, SecondHalf, (3, 3)),
        action(20, "toggleMode"),
        press(24, FirstHalf, (2, 2)),
        release(25, FirstHalf, (2, 2)),
        press(39, SecondHalf, (5, 5)),
        action(40, "toggleMode"),
        release(42, FirstHalf, (5, 5)),
        action(70, "clearLoop"),
        press(75, FirstHalf, (7, 7)),
        release(77, SecondHalf, (7, 7)),
    ]
}

/// Draws on the first page, toggles a tile off again, and draws on the pages Advance turns to.
fn sequencer_script() -> Vec<Step> {
    use StepPhase::{FirstHalf, Stopped};
    let mut script = Vec::new();
    for (tick, tile) in [(1, (0, 0)), (2, (3, 5)), (3, (7, 2)), (6, (3, 5))] {
        script.push(press(tick, Stopped, tile));
        script.push(release(tick + 1, Stopped, tile));
    }
    let later = [
        (12, (1, 1)),
        (20, (6, 6)),
        (30, (2, 7)),
        (50, (5, 0)),
        (70, (1, 1)),
    ];
    for (tick, tile) in later {
        script.push(press(tick, FirstHalf, tile));
        script.push(release(tick + 1, FirstHalf, tile));
    }
    script
}

/// Draws three tiles in Low/Med/High, turns one up to High and one down to Low while held, turns
/// another below Low to switch it off, and taps a lit tile off.
fn sequencer_levels_script() -> Vec<Step> {
    use StepPhase::{FirstHalf, Stopped};
    let adjust = |tick, (x, y), delta| (tick, FirstHalf, DeviceInput::GridAdjust { x, y, delta });
    vec![
        press(1, Stopped, (0, 0)),
        release(2, Stopped, (0, 0)),
        press(3, Stopped, (3, 5)),
        release(4, Stopped, (3, 5)),
        press(5, Stopped, (7, 2)),
        release(6, Stopped, (7, 2)),
        press(10, FirstHalf, (0, 0)),
        adjust(10, (0, 0), 1),
        release(11, FirstHalf, (0, 0)),
        press(20, FirstHalf, (3, 5)),
        adjust(21, (3, 5), -1),
        release(22, FirstHalf, (3, 5)),
        press(30, FirstHalf, (7, 2)),
        adjust(30, (7, 2), -2),
        release(31, FirstHalf, (7, 2)),
        press(40, FirstHalf, (0, 0)),
        release(41, FirstHalf, (0, 0)),
    ]
}

#[test]
fn every_option_value_names_an_option_of_its_behavior() {
    for (id, key, _) in OPTION_VALUES {
        assert!(
            menu(id).0.iter().any(|item| item.key == key),
            "{id} has no {key}"
        );
    }
}

fn play_cases() -> Vec<Case> {
    let full =
        |label: &str, id, config, script| case(label.into(), id, config, script, Detail::Full);
    let pages = json!({"pagesX": 2, "pagesY": 2, "advanceSteps": 8});
    vec![
        full("keys", "keys", Value::Null, keys_script()),
        full(
            "keys quantize=\"step\"",
            "keys",
            json!({"quantize": "step"}),
            keys_script(),
        ),
        full("looper", "looper", Value::Null, looper_script()),
        full(
            "looper lengthSteps=5",
            "looper",
            json!({"lengthSteps": 5}),
            looper_script(),
        ),
        full("sequencer", "sequencer", Value::Null, sequencer_script()),
        full("sequencer pages", "sequencer", pages, sequencer_script()),
        full(
            "sequencer levelMode=\"low_med_high\"",
            "sequencer",
            json!({"levelMode": "low_med_high"}),
            sequencer_levels_script(),
        ),
    ]
}

pub(super) fn cases() -> Vec<Case> {
    let mut cases: Vec<Case> = own_world_ids()
        .map(|id| case(id.into(), id, Value::Null, taps(), Detail::Full))
        .collect();
    let spawning = Value::Object(life_spawning());
    cases.push(case(
        "life spawning".into(),
        "life",
        spawning,
        taps(),
        Detail::Full,
    ));
    let mut glider: Vec<Step> = (1..=TICKS)
        .step_by(GLIDER_SPACING)
        .map(|tick| action(tick, "spawnGlider"))
        .collect();
    glider.extend(taps());
    cases.push(case(
        "life glider".into(),
        "life",
        Value::Null,
        glider,
        Detail::Full,
    ));
    cases.extend(play_cases());
    for id in own_world_ids() {
        cases.extend(option_cases(id));
        cases.extend(action_case(id));
    }
    cases
}
