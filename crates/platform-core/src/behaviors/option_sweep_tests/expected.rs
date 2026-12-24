//! Every finding the option sweep makes on purpose, word for word, under its reason. A new
//! finding fails, even for an option listed here, and so does an entry that is no longer found,
//! so a fix shows up as a stale entry to delete. A finding marked "(a tenth up)" is a dead zone
//! wider than one step: rescale the option so its whole travel does something instead of listing it.

const OFF: &str = "0 is off: the world was told to rest";
const EXTREME: &str = "a physical extreme: with no fade or damping the grid fills";
const CAP: &str = "a cap: only reached after many presses or minutes of spawning";
const OFFSET: &str = "an offset within the spawn interval: values a whole interval apart match";
const NO_FADE: &str = "0 is off: nothing fades, so the lit tiles stand still";
const CALM: &str = "0 is off: with no wind or no erosion the dunes rest";
const FOREVER: &str = "0 is forever: crystals never dissolve, so they fill the grid";
const SPIRAL: &str = "at Threshold 1 the spirals turn with period States";
const FLOOD: &str = "a physical extreme: rain or grass on every tile every step fills the grid";
const COLD: &str =
    "0 is absolute zero: only Noise flips spins, so the field orders into one domain";
const EVERY_STEP: &str = "a physical extreme: a drop or seed on every step outpaces fading";
const NO_ZOOM: &str = "0 is off: with no zoom the view circles the same spot";
const NO_SPREAD: &str = "0 is off: fire never spreads, so only single trees burn in a full forest";
const RESEED: &str = "0 is off: the seed colonies never grow, bleach after 32 steps and are replanted on the same bottom tiles, so only that replant accent repeats";
const PUMPED: &str = "a physical extreme: a Wave impulse every step or two, or an Ink drop every step, pumps the field faster than Damping or Fade drains it";
const SLOWEST: &str =
    "the slowest setting: growth, seeding, wind or fading comes less than once in ten steps";
const ROW_ACCENT: &str =
    "changes only the trigger a cleared row sends; few rows clear in 300 ticks";
const UNDRAWN: &str = "sequencer pages only differ once they are drawn on";
const UNLEVELED: &str =
    "on/off plays every tile at Intensity, and a tap lights at Med, so the levels need a turned tile";
const HUDDLE: &str = "0 is off: with no separation the flock huddles onto a few tiles";
const LOOK: &str = "a color scheme: it changes only how the grid looks, not what it plays";
const LIFE_AT_REST: &str =
    "with no spawning, Life settles into still lifes and blinkers or dies out, and rests until pressed";

pub(super) const EXPECTED: &[(&str, &[&str])] = &[
    (
        OFF,
        &[
            "brain: seedInterval=0 untouched stays empty",
            "dla: spawnInterval=0 untouched barely moves",
            "dla: spawnInterval=0 pressed barely moves",
            "dla: spawnInterval=0 untouched freezes",
            "dla: spawnInterval=0 pressed freezes",
            "life: at randomCellsPerTick=2 randomTickInterval=4 randomTickInterval=0 untouched loops every 2 ticks",
            "life: at randomCellsPerTick=2 randomTickInterval=4 randomTickInterval=0 pressed dies out",
            "raindrops: autoDropInterval=0 untouched stays empty",
            "raindrops: autoDropInterval=0 pressed dies out",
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
            "vines: growthPct=0 untouched freezes",
            "vines: growthPct=0 pressed freezes",
            "reaction_diffusion: seedInterval=0 pressed dies out",
            "forest_fire: growChancePct=0 untouched barely moves",
            "forest_fire: growChancePct=0 pressed barely moves",
            "forest_fire: growChancePct=0 pressed freezes",
            "reaction_diffusion: seedInterval=0 untouched barely moves",
            "reaction_diffusion: seedInterval=0 pressed barely moves",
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
            "life: gliderSpawnInterval=0 pressed dies out",
            "life: randomCellsPerTick=0 untouched loops every 2 ticks",
            "life: gliderSpawnInterval=0 untouched loops every 2 ticks",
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
        ],
    ),
    (
        COLD,
        &[
            "ising: temperaturePct=0 untouched saturates",
            "ising: temperaturePct=0 pressed saturates",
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
        UNLEVELED,
        &[
            "sequencer: levelMode=\"on_off\" and \"low_med_high\" play the same",
            "sequencer: levelLow=0 and 31 play the same",
            "sequencer: levelLow=31 and 63 play the same",
            "sequencer: levelLow=63 and 95 play the same",
            "sequencer: levelLow=95 and 127 play the same",
            "sequencer: levelMed=0 and 31 play the same",
            "sequencer: levelMed=31 and 63 play the same",
            "sequencer: levelMed=63 and 95 play the same",
            "sequencer: levelMed=95 and 127 play the same",
            "sequencer: levelHigh=0 and 31 play the same",
            "sequencer: levelHigh=31 and 63 play the same",
            "sequencer: levelHigh=63 and 95 play the same",
            "sequencer: levelHigh=95 and 127 play the same",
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
            "crystal_growth: seedStep=31 and 63 play the same",
            "dla: spawnStep=31 and 63 play the same",
            "life: at randomCellsPerTick=2 randomTickInterval=4 spawnStep=31 and 63 play the same",
        ],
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
        SLOWEST,
        &[
            "twinkle: starLife=32 untouched barely moves",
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
            "life: at randomCellsPerTick=2 randomTickInterval=4 randomTickInterval=20 untouched barely moves",
            "life: at randomCellsPerTick=2 randomTickInterval=4 randomTickInterval=20 pressed barely moves",
        ],
    ),
    (
        EVERY_STEP,
        &[
            "crystal_growth: seedInterval=1 untouched saturates",
            "crystal_growth: seedInterval=1 pressed saturates",
        ],
    ),
    (
        NO_ZOOM,
        &[
            "fractal_explorer: zoomRatePct=0 untouched loops every 24 ticks",
            "fractal_explorer: zoomRatePct=0 pressed loops every 16 ticks",
            "fractal_explorer: zoomRatePct=0 untouched loops every 18 ticks",
            "fractal_explorer: zoomRatePct=0 pressed loops every 18 ticks",
            "fractal_explorer: zoomRatePct=0 untouched loops every 16 ticks",
            "fractal_explorer: zoomRatePct=0 untouched loops every 14 ticks",
            "fractal_explorer: zoomRatePct=0 pressed loops every 14 ticks",
        ],
    ),
    (
        RESEED,
        &[
            "coral: growthPct=0 untouched loops every 32 ticks",
            "coral: growthPct=0 pressed loops every 32 ticks",
        ],
    ),
    (
        PUMPED,
        &[
            "wave: autoImpulseInterval=1 untouched saturates",
            "wave: autoImpulseInterval=1 pressed saturates",
            "wave: autoImpulseInterval=2 untouched saturates",
            "wave: autoImpulseInterval=2 pressed saturates",
            "ink: autoDropInterval=1 untouched saturates",
            "ink: autoDropInterval=1 pressed saturates",
        ],
    ),
    (
        NO_SPREAD,
        &[
            "forest_fire: spreadChancePct=0 untouched saturates",
            "forest_fire: spreadChancePct=0 pressed saturates",
        ],
    ),
    (
        HUDDLE,
        &[
            "boids: separationPct=0 untouched barely moves",
            "boids: separationPct=0 pressed barely moves",
        ],
    ),
    (
        LOOK,
        &[
            "pong: colorScheme=\"classic\" and \"lawn\" play the same",
            "pong: colorScheme=\"lawn\" and \"sandcourt\" play the same",
        ],
    ),
];
