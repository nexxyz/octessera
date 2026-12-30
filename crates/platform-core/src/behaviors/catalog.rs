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
        BehaviorCategory {
            id: "listening",
            label: "Listening",
        },
    ]
}

/// Every behavior, grouped by category in Build menu order.
pub fn behavior_catalog() -> &'static [BehaviorCatalogEntry] {
    &BEHAVIOR_CATALOG
}

const BUILD_MENU_ORDER: [NativeBehavior; NativeBehavior::ALL.len()] = [
    NativeBehavior::None,
    NativeBehavior::Keys,
    NativeBehavior::Looper,
    NativeBehavior::Sequencer,
    NativeBehavior::Weave,
    NativeBehavior::Breaks,
    NativeBehavior::Clave,
    NativeBehavior::Euclid,
    NativeBehavior::Fills,
    NativeBehavior::Groove,
    NativeBehavior::Polyrhythm,
    NativeBehavior::Cadence,
    NativeBehavior::Canon,
    NativeBehavior::Chords,
    NativeBehavior::Contour,
    NativeBehavior::Motif,
    NativeBehavior::Ostinato,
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
    NativeBehavior::Boids,
    NativeBehavior::Bounce,
    NativeBehavior::Bubbles,
    NativeBehavior::Gravity,
    NativeBehavior::LavaLamp,
    NativeBehavior::Orbit,
    NativeBehavior::SandRipples,
    NativeBehavior::Blockout,
    NativeBehavior::Pong,
    NativeBehavior::Spectrum,
    NativeBehavior::Volumes,
    NativeBehavior::Waveform,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picker_lists_none_first_then_each_category_alphabetically() {
        assert_eq!(behavior_catalog()[0].id, "none");
        for category in behavior_categories() {
            let labels = behavior_catalog()
                .iter()
                .filter(|entry| entry.category_id == category.id && entry.id != "none")
                .map(|entry| entry.label)
                .collect::<Vec<_>>();
            let mut sorted = labels.clone();
            sorted.sort_unstable();
            assert_eq!(labels, sorted, "{} is not alphabetical", category.label);
        }
        let categories = behavior_categories()
            .iter()
            .map(|category| category.id)
            .collect::<Vec<_>>();
        let mut seen = behavior_catalog()
            .iter()
            .map(|entry| entry.category_id)
            .collect::<Vec<_>>();
        seen.dedup();
        assert_eq!(seen, categories, "a category is split or out of order");
    }
}
