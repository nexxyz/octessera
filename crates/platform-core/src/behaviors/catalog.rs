use super::NativeBehavior;

/// A Build menu section; the catalog entries with its id are its behaviors.
pub struct BehaviorCategory {
    pub id: &'static str,
    pub label: &'static str,
}

pub struct BehaviorCatalogEntry {
    pub id: &'static str,
    pub label: &'static str,
    pub category_id: &'static str,
}

pub fn behavior_categories() -> &'static [BehaviorCategory] {
    &[
        BehaviorCategory {
            id: "play",
            label: "Human",
        },
        BehaviorCategory {
            id: "rhythm",
            label: "Rhythm",
        },
        BehaviorCategory {
            id: "musical",
            label: "Musical",
        },
        BehaviorCategory {
            id: "cellular",
            label: "Cellular",
        },
        BehaviorCategory {
            id: "fields",
            label: "Fields",
        },
        BehaviorCategory {
            id: "geometry",
            label: "Geometry",
        },
        BehaviorCategory {
            id: "growth",
            label: "Growth",
        },
        BehaviorCategory {
            id: "motion",
            label: "Motion",
        },
        BehaviorCategory {
            id: "games",
            label: "Games",
        },
    ]
}

/// Every behavior, grouped by category in Build menu order.
pub fn behavior_catalog() -> &'static [BehaviorCatalogEntry] {
    &BEHAVIOR_CATALOG
}

const BUILD_MENU_ORDER: [NativeBehavior; NativeBehavior::ALL.len()] = [
    NativeBehavior::Keys,
    NativeBehavior::Looper,
    NativeBehavior::None,
    NativeBehavior::Sequencer,
    NativeBehavior::Weave,
    NativeBehavior::Polyrhythm,
    NativeBehavior::Breaks,
    NativeBehavior::Fills,
    NativeBehavior::Clave,
    NativeBehavior::Groove,
    NativeBehavior::Euclid,
    NativeBehavior::Ostinato,
    NativeBehavior::Motif,
    NativeBehavior::Canon,
    NativeBehavior::Chords,
    NativeBehavior::Contour,
    NativeBehavior::Cadence,
    NativeBehavior::Phrase,
    NativeBehavior::Ant,
    NativeBehavior::Brain,
    NativeBehavior::Cyclic,
    NativeBehavior::ForestFire,
    NativeBehavior::Life,
    NativeBehavior::PredatorPrey,
    NativeBehavior::Twinkle,
    NativeBehavior::Ink,
    NativeBehavior::Ising,
    NativeBehavior::Kuramoto,
    NativeBehavior::Lightning,
    NativeBehavior::Raindrops,
    NativeBehavior::ReactionDiffusion,
    NativeBehavior::Rivers,
    NativeBehavior::Wave,
    NativeBehavior::FractalExplorer,
    NativeBehavior::MazeGrowth,
    NativeBehavior::Shapes,
    NativeBehavior::Coral,
    NativeBehavior::Cracks,
    NativeBehavior::CrystalGrowth,
    NativeBehavior::Dla,
    NativeBehavior::Physarum,
    NativeBehavior::Vines,
    NativeBehavior::Bounce,
    NativeBehavior::Bubbles,
    NativeBehavior::Gravity,
    NativeBehavior::Boids,
    NativeBehavior::LavaLamp,
    NativeBehavior::Orbit,
    NativeBehavior::SandRipples,
    NativeBehavior::Blockout,
    NativeBehavior::Pong,
];

const BEHAVIOR_CATALOG: [BehaviorCatalogEntry; NativeBehavior::ALL.len()] = {
    let mut entries = [const {
        BehaviorCatalogEntry {
            id: "",
            label: "",
            category_id: "",
        }
    }; NativeBehavior::ALL.len()];
    let mut index = 0;
    while index < entries.len() {
        let behavior = BUILD_MENU_ORDER[index];
        entries[index] = BehaviorCatalogEntry {
            id: behavior.id(),
            label: behavior.label(),
            category_id: behavior.category_id(),
        };
        index += 1;
    }
    entries
};
