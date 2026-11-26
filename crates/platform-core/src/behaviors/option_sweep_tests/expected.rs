//! Every finding the option sweep makes on purpose, word for word, under its reason. A new
//! finding fails, even for an option listed here, and so does an entry that is no longer found,
//! so a fix shows up as a stale entry to delete.

const OFF: &str = "0 is off: the world was told to rest";
const EXTREME: &str = "a physical extreme: with no fade or damping the grid fills";
const CAP: &str = "a cap: only reached after many presses or minutes of spawning";
const OFFSET: &str = "an offset within the spawn interval: values a whole interval apart match";
const NO_FADE: &str = "0 is off: nothing fades, so the lit tiles stand still";
const CALM: &str = "0 is off: with no wind or no erosion the dunes rest";
const FOREVER: &str = "0 is forever: crystals never dissolve, so they fill the grid";
const SPIRAL: &str = "at Threshold 1 the spirals turn with period States";
const FLOOD: &str = "a physical extreme: rain or grass on every tile every step fills the grid";
const COLD: &str = "0 and 1 are frozen: with next to no heat the field pulls every spin one way";
const LONE_ANT: &str = "with no ants spawning, the one pressed ant's fixed rules fall into a cycle";
const SMOULDER: &str =
    "fire that barely spreads burns single trees, and the forest stays nearly full";
const EVERY_STEP: &str = "a physical extreme: a drop or seed on every step outpaces fading";
const DRY: &str = "at 1 % rain the water dries before it gathers into a visible stream";
const NO_ZOOM: &str = "0 is off: with no zoom the view circles the same spot";
const GLIDER_PILE: &str = "a glider every step lands on the last one and stamps a still block";
const SLOWEST: &str =
    "the slowest setting: growth, seeding, wind or fading comes less than once in ten steps";
const ROW_ACCENT: &str =
    "changes only the trigger a cleared row sends; few rows clear in 300 ticks";
const SPAWN_COUNT: &str = "only with Spawn Count above 0";
const UNDRAWN: &str = "sequencer pages only differ once they are drawn on";
const LIFE_AT_REST: &str =
    "with no spawning, Life settles into still lifes and blinkers or dies out, and rests until pressed";

pub(super) const EXPECTED: &[(&str, &[&str])] = &[
    (
        OFF,
        &[
            "brain: seedInterval=0 untouched stays empty",
            "brain: seedInterval=0 pressed dies out",
            "brain: randomSeedCells=0 untouched stays empty",
            "brain: randomSeedCells=0 pressed dies out",
            "twinkle: birthChancePct=0 untouched dies out",
            "twinkle: birthChancePct=0 pressed dies out",
            "ink: autoDropInterval=0 untouched dies out",
            "ink: autoDropInterval=0 pressed dies out",
            "rivers: rainPct=0 untouched dies out",
            "rivers: rainPct=0 pressed dies out",
            "wave: autoImpulseInterval=0 untouched dies out",
            "wave: autoImpulseInterval=0 pressed dies out",
            "shapes: autoPulseInterval=0 untouched dies out",
            "shapes: autoPulseInterval=0 pressed dies out",
            "bubbles: spawnInterval=0 untouched stays empty",
            "bubbles: spawnInterval=0 pressed dies out",
            "gravity: spawnRatePct=0 untouched stays empty",
            "gravity: spawnRatePct=0 pressed dies out",
            "forest_fire: growChancePct=0 untouched freezes",
            "forest_fire: spreadChancePct=0 untouched saturates",
            "vines: growthPct=0 untouched freezes",
            "vines: growthPct=0 pressed freezes",
            "forest_fire: spreadChancePct=0 pressed saturates",
            "reaction_diffusion: seedInterval=0 pressed dies out",
            "forest_fire: growChancePct=0 untouched barely moves",
            "forest_fire: growChancePct=0 pressed barely moves",
            "forest_fire: growChancePct=0 pressed freezes",
            "reaction_diffusion: seedInterval=0 untouched barely moves",
            "reaction_diffusion: seedInterval=0 pressed barely moves",
            "coral: growthPct=0 untouched loops every 32 ticks",
            "coral: growthPct=0 pressed loops every 32 ticks",
            "crystal_growth: growthChancePct=0 untouched barely moves",
            "crystal_growth: growthChancePct=0 pressed barely moves",
            "crystal_growth: seedInterval=0 untouched barely moves",
            "crystal_growth: seedInterval=0 pressed barely moves",
        ],
    ),
    (
        LIFE_AT_REST,
        &[
            "life: randomCellsPerTick=0 pressed dies out",
            "life: randomTickInterval=1 pressed dies out",
            "life: randomTickInterval=20 pressed dies out",
            "life: gliderSpawnInterval=0 pressed dies out",
            "life: spawnStep=0 pressed dies out",
            "life: spawnStep=63 pressed dies out",
            "life: randomTickInterval=10 pressed dies out",
            "life: spawnStep=31 pressed dies out",
            "life: randomCellsPerTick=0 untouched loops every 2 ticks",
            "life: randomTickInterval=1 untouched loops every 2 ticks",
            "life: randomTickInterval=10 untouched loops every 2 ticks",
            "life: randomTickInterval=20 untouched loops every 2 ticks",
            "life: randomTickInterval=2 untouched loops every 2 ticks",
            "life: randomTickInterval=2 pressed dies out",
            "life: gliderSpawnInterval=0 untouched loops every 2 ticks",
            "life: spawnStep=0 untouched loops every 2 ticks",
            "life: spawnStep=31 untouched loops every 2 ticks",
            "life: spawnStep=63 untouched loops every 2 ticks",
            "life: spawnStep=1 untouched loops every 2 ticks",
            "life: spawnStep=1 pressed dies out",
        ],
    ),
    (
        EXTREME,
        &[
            "ink: fadePct=0 untouched saturates",
            "physarum: evaporationPct=0 untouched saturates",
            "physarum: evaporationPct=0 pressed saturates",
            "ink: fadePct=0 pressed saturates",
            "wave: dampingPct=0 untouched saturates",
            "wave: dampingPct=0 pressed saturates",
        ],
    ),
    (
        FLOOD,
        &[
            "rivers: rainPct=100 untouched saturates",
            "rivers: rainPct=100 pressed saturates",
            "predator_prey: grassGrowChancePct=100 untouched saturates",
            "predator_prey: grassGrowChancePct=100 pressed saturates",
        ],
    ),
    (
        COLD,
        &[
            "ising: temperaturePct=0 untouched saturates",
            "ising: temperaturePct=0 pressed saturates",
            "ising: temperaturePct=1 untouched saturates",
            "ising: temperaturePct=1 pressed saturates",
        ],
    ),
    (
        NO_FADE,
        &[
            "twinkle: fadeChancePct=0 untouched freezes",
            "twinkle: fadeChancePct=0 pressed freezes",
        ],
    ),
    (
        FOREVER,
        &[
            "crystal_growth: cellLife=0 untouched saturates",
            "crystal_growth: cellLife=0 pressed saturates",
        ],
    ),
    (
        CALM,
        &[
            "sand_ripples: windStrengthPct=0 untouched freezes",
            "sand_ripples: windStrengthPct=0 pressed freezes",
            "sand_ripples: erosionPct=0 untouched freezes",
            "sand_ripples: erosionPct=0 pressed freezes",
        ],
    ),
    (
        ROW_ACCENT,
        &["blockout: rowSpawn=\"stable\" and \"new\" play the same"],
    ),
    (
        UNDRAWN,
        &[
            "sequencer: pagesX=1 and 2 play the same",
            "sequencer: pagesX=2 and 3 play the same",
            "sequencer: pagesX=3 and 4 play the same",
            "sequencer: pagesY=1 and 2 play the same",
            "sequencer: pagesY=2 and 3 play the same",
            "sequencer: pagesY=3 and 4 play the same",
            "sequencer: pageX=1 and 2 play the same",
            "sequencer: pageX=2 and 3 play the same",
            "sequencer: pageX=3 and 4 play the same",
            "sequencer: pageY=1 and 2 play the same",
            "sequencer: pageY=2 and 3 play the same",
            "sequencer: pageY=3 and 4 play the same",
            "sequencer: advanceSteps=0 and 16 play the same",
            "sequencer: advanceSteps=16 and 32 play the same",
            "sequencer: advanceSteps=32 and 48 play the same",
            "sequencer: advanceSteps=48 and 64 play the same",
        ],
    ),
    (
        CAP,
        &[
            "ant: maxAnts=25 and 50 play the same",
            "ant: maxAnts=50 and 75 play the same",
            "ant: maxAnts=75 and 100 play the same",
            "bounce: maxBalls=30 and 60 play the same",
            "bounce: maxBalls=60 and 80 play the same",
            "bounce: maxBalls=80 and 100 play the same",
            "bubbles: maxBubbles=12 and 24 play the same",
            "bubbles: maxBubbles=24 and 44 play the same",
            "bubbles: maxBubbles=44 and 64 play the same",
        ],
    ),
    (
        OFFSET,
        &[
            "brain: spawnStep=31 and 63 play the same",
            "life: spawnStep=0 and 31 play the same",
            "life: spawnStep=31 and 63 play the same",
            "crystal_growth: seedStep=31 and 63 play the same",
            "dla: spawnStep=31 and 63 play the same",
        ],
    ),
    (
        SPAWN_COUNT,
        &[
            "life: randomTickInterval=1 and 10 play the same",
            "life: randomTickInterval=10 and 20 play the same",
        ],
    ),
    (
        LONE_ANT,
        &["ant: autoSpawnInterval=0 pressed loops every 32 ticks"],
    ),
    (
        SPIRAL,
        &[
            "cyclic: threshold=1 untouched loops every 4 ticks",
            "cyclic: threshold=1 pressed loops every 4 ticks",
            "cyclic: at threshold=1 states=3 untouched loops every 3 ticks",
            "cyclic: at threshold=1 states=3 pressed loops every 3 ticks",
            "cyclic: at threshold=1 states=4 untouched loops every 4 ticks",
            "cyclic: at threshold=1 states=4 pressed loops every 4 ticks",
            "cyclic: at threshold=1 states=6 untouched loops every 6 ticks",
            "cyclic: at threshold=1 states=6 pressed loops every 6 ticks",
            "cyclic: at threshold=1 states=8 untouched loops every 8 ticks",
            "cyclic: at threshold=1 states=8 pressed loops every 8 ticks",
            "cyclic: at threshold=1 range=1 untouched loops every 4 ticks",
            "cyclic: at threshold=1 range=1 pressed loops every 4 ticks",
        ],
    ),
    (
        SMOULDER,
        &[
            "forest_fire: spreadChancePct=1 untouched saturates",
            "forest_fire: spreadChancePct=1 pressed saturates",
        ],
    ),
    (
        GLIDER_PILE,
        &[
            "life: gliderSpawnInterval=1 untouched freezes",
            "life: gliderSpawnInterval=1 pressed freezes",
        ],
    ),
    (
        SLOWEST,
        &[
            "twinkle: birthChancePct=1 untouched dies out",
            "twinkle: birthChancePct=1 pressed dies out",
            "twinkle: birthChancePct=1 untouched barely moves",
            "twinkle: birthChancePct=1 pressed barely moves",
            "twinkle: birthChancePct=1 untouched freezes",
            "twinkle: birthChancePct=1 pressed freezes",
            "twinkle: fadeChancePct=1 untouched freezes",
            "twinkle: fadeChancePct=1 pressed freezes",
            "twinkle: fadeChancePct=1 untouched barely moves",
            "twinkle: fadeChancePct=1 pressed barely moves",
            "twinkle: starLife=32 pressed barely moves",
            "coral: growthPct=1 pressed barely moves",
            "coral: growthPct=1 untouched barely moves",
            "crystal_growth: growthChancePct=1 untouched barely moves",
            "crystal_growth: growthChancePct=1 pressed barely moves",
            "crystal_growth: seedInterval=64 pressed barely moves",
            "crystal_growth: seedInterval=64 untouched barely moves",
            "dla: spawnInterval=20 untouched barely moves",
            "dla: spawnInterval=20 pressed barely moves",
            "vines: growthPct=1 untouched barely moves",
            "vines: growthPct=1 pressed barely moves",
            "sand_ripples: windStrengthPct=1 untouched barely moves",
            "sand_ripples: windStrengthPct=1 pressed barely moves",
            "sand_ripples: erosionPct=1 untouched barely moves",
            "sand_ripples: erosionPct=1 pressed barely moves",
        ],
    ),
    (
        EVERY_STEP,
        &[
            "ink: autoDropInterval=1 untouched saturates",
            "ink: autoDropInterval=1 pressed saturates",
            "wave: autoImpulseInterval=1 untouched saturates",
            "wave: autoImpulseInterval=1 pressed saturates",
            "crystal_growth: seedInterval=1 untouched saturates",
            "crystal_growth: seedInterval=1 pressed saturates",
        ],
    ),
    (
        DRY,
        &[
            "rivers: rainPct=1 untouched dies out",
            "rivers: rainPct=1 pressed dies out",
        ],
    ),
    (
        NO_ZOOM,
        &[
            "fractal_explorer: zoomRatePct=0 untouched loops every 24 ticks",
            "fractal_explorer: zoomRatePct=0 pressed loops every 22 ticks",
        ],
    ),
];
