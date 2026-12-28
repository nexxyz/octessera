use super::native_impl::config_items::CLEAR_GRID;
use super::pattern_music::{
    self, pattern_config_menu, pattern_init, pattern_on_input, pattern_on_tick,
    pattern_render_model, pattern_restore, pattern_save,
};
use super::{cellular, fields, games, geometry, growth, motion};
use super::{play, BehaviorWorld, KeptAtRestart, Pages, PatternBehaviorState};
use crate::behavior::{
    ActionAnswer, BehaviorConfigItem, BehaviorConfigItemType, BehaviorContext, BehaviorRenderModel,
    DeviceInput, StepPhase,
};
use serde_json::Value;

/// Registers every native behavior once. A world row names the behavior, its saved id, its Build
/// menu label and category, and the state type that implements `BehaviorWorld`; a pattern row
/// names a pattern-music behavior, which shares `PatternBehaviorState`. Row order is the registry
/// order of `NativeBehavior::ALL`; the Build menu order lives in `catalog.rs`.
macro_rules! native_behaviors {
    (
        worlds { $($world:ident($id:literal, $label:literal, $category:literal, $state:ty),)* }
        patterns { $($pattern:ident($p_id:literal, $p_label:literal, $p_category:literal),)* }
    ) => {
        #[derive(Clone, Debug, PartialEq)]
        pub enum NativeBehaviorState {
            $($world($state),)*
            Pattern(PatternBehaviorState),
        }

        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum NativeBehavior {
            $($world,)*
            $($pattern,)*
        }

        impl NativeBehavior {
            /// Every native behavior in registry order.
            pub const ALL: [NativeBehavior; [$($id,)* $($p_id,)*].len()] =
                [$(NativeBehavior::$world,)* $(NativeBehavior::$pattern,)*];

            pub const fn id(self) -> &'static str {
                match self {
                    $(NativeBehavior::$world => $id,)*
                    $(NativeBehavior::$pattern => $p_id,)*
                }
            }

            pub(super) const fn label(self) -> &'static str {
                match self {
                    $(NativeBehavior::$world => $label,)*
                    $(NativeBehavior::$pattern => $p_label,)*
                }
            }

            pub(super) const fn category_id(self) -> &'static str {
                match self {
                    $(NativeBehavior::$world => $category,)*
                    $(NativeBehavior::$pattern => $p_category,)*
                }
            }

            pub fn is_pattern(self) -> bool {
                matches!(self, $(NativeBehavior::$pattern)|*)
            }

            pub fn init(self, config: Value) -> Result<NativeBehaviorState, String> {
                Ok(match self {
                    $(Self::$world => NativeBehaviorState::$world(<$state>::init(config)?),)*
                    _ => NativeBehaviorState::Pattern(pattern_init(self.id(), config)?),
                })
            }

            pub fn deserialize(self, data: Value) -> Result<NativeBehaviorState, String> {
                Ok(match self {
                    $(Self::$world => NativeBehaviorState::$world(<$state>::restore(data)?),)*
                    _ => NativeBehaviorState::Pattern(pattern_restore(self.id(), data)?),
                })
            }

            fn check_state(self, state: &NativeBehaviorState) -> Result<(), String> {
                let holds = match (self, state) {
                    $((NativeBehavior::$world, NativeBehaviorState::$world(_)) => true,)*
                    (behavior, NativeBehaviorState::Pattern(_)) => behavior.is_pattern(),
                    _ => false,
                };
                holds
                    .then_some(())
                    .ok_or_else(|| format!("state mismatch for behavior {}", self.id()))
            }
        }

        impl NativeBehaviorState {
            fn on_input(self, input: DeviceInput, context: &mut BehaviorContext) -> Self {
                match self {
                    $(Self::$world(state) => {
                        Self::$world(world_input(state, input, context))
                    })*
                    Self::Pattern(state) => Self::Pattern(pattern_on_input(state, input, context)),
                }
            }

            fn on_tick(self, context: &mut BehaviorContext) -> Self {
                match self {
                    $(Self::$world(state) => Self::$world(<$state>::on_tick(state, context)),)*
                    Self::Pattern(state) => Self::Pattern(pattern_on_tick(state, context)),
                }
            }

            pub(crate) fn render_model(&self) -> BehaviorRenderModel {
                match self {
                    $(Self::$world(state) => <$state>::render_model(state),)*
                    Self::Pattern(state) => pattern_render_model(state),
                }
            }

            /// What the grid shows: the page seen, where the behavior has pages.
            pub(crate) fn seen_model(&self) -> BehaviorRenderModel {
                match self {
                    $(Self::$world(state) => <$state>::seen_model(state),)*
                    Self::Pattern(state) => pattern_render_model(state),
                }
            }

            /// The behavior's pages; None for one that has a single grid.
            pub fn pages(&self) -> Option<Pages> {
                match self {
                    $(Self::$world(state) => <$state>::pages(state),)*
                    Self::Pattern(_) => None,
                }
            }

            pub(crate) fn turn_page(&mut self, page: (usize, usize)) {
                match self {
                    $(Self::$world(state) => <$state>::turn_page(state, page),)*
                    Self::Pattern(_) => {}
                }
            }

            fn serialize(&self) -> Result<Value, String> {
                match self {
                    $(Self::$world(state) => <$state>::save(state),)*
                    Self::Pattern(state) => pattern_save(state),
                }
            }

            /// The whole state, every setting a save leaves out (a single-page Sequencer's page
            /// rows) included; `world_setting` reads a setting from it.
            pub fn full_state(&self) -> Result<Value, String> {
                match self {
                    $(Self::$world(state) => super::native_impl::serialize(state),)*
                    Self::Pattern(state) => super::native_impl::serialize(state),
                }
            }

            fn config_menu(&self) -> Vec<BehaviorConfigItem> {
                match self {
                    $(Self::$world(_) => <$state>::config_menu(),)*
                    Self::Pattern(_) => pattern_config_menu(),
                }
            }

            /// What the behavior says of its action `action_type`, which left it in this state.
            pub fn action_answer(&self, action_type: &str) -> Option<ActionAnswer> {
                match self {
                    $(Self::$world(state) => <$state>::action_answer(state, action_type),)*
                    Self::Pattern(_) => None,
                }
            }

            pub(crate) fn reset_transport_phase(&mut self) {
                match self {
                    $(Self::$world(state) => <$state>::reset_transport_phase(state),)*
                    Self::Pattern(state) => pattern_music::reset_transport_phase(state),
                }
            }

            /// The step it plays next in the cycle it counts steps through, and that cycle's
            /// length; None for a world that counts none.
            pub(crate) fn step_in_cycle(&self) -> Option<(usize, usize)> {
                match self {
                    $(Self::$world(state) => <$state>::step_in_cycle(state),)*
                    Self::Pattern(state) => Some(pattern_music::step_in_cycle(state)),
                }
            }

            pub(crate) fn stand_at(&mut self, step: usize) {
                match self {
                    $(Self::$world(state) => <$state>::stand_at(state, step),)*
                    Self::Pattern(state) => pattern_music::stand_at(state, step),
                }
            }

            pub(crate) fn pass_step(&mut self) {
                match self {
                    $(Self::$world(state) => <$state>::pass_step(state),)*
                    Self::Pattern(state) => state.phase += 1,
                }
            }

            /// Whether it has a world that moves by itself, which Freeze Grid stops.
            pub fn moves_by_itself(&self) -> bool {
                match self {
                    $(Self::$world(_) => <$state>::moves_by_itself(),)*
                    Self::Pattern(_) => true,
                }
            }

            /// What the running world keeps when it starts over with `config`, and the config it
            /// starts with.
            pub fn restart_with(&self, config: Value) -> (KeptAtRestart, Value) {
                match self {
                    $(Self::$world(state) => <$state>::restart_with(state, config),)*
                    Self::Pattern(state) => pattern_music::restart_with(state, config),
                }
            }

            pub(crate) fn end_recorded_presses(&mut self, phase: StepPhase) {
                match self {
                    $(Self::$world(state) => <$state>::end_recorded_presses(state, phase),)*
                    Self::Pattern(_) => {}
                }
            }

            /// Takes over the keys down, and the presses already played ahead, from `before`.
            pub(crate) fn keep_presses(&mut self, before: &Self) {
                match (self, before) {
                    $((Self::$world(state), Self::$world(before)) => {
                        <$state>::keep_presses(state, before)
                    })*
                    _ => {}
                }
            }

            pub(crate) fn forget_presses_ahead(&mut self) {
                match self {
                    $(Self::$world(state) => <$state>::forget_presses_ahead(state),)*
                    Self::Pattern(_) => {}
                }
            }

            pub(crate) fn strike_held_presses_again(&mut self) {
                match self {
                    $(Self::$world(state) => <$state>::strike_held_presses_again(state),)*
                    Self::Pattern(_) => {}
                }
            }

            /// Sets the settings row `key` to `value`, already fitted with `fit_setting`, on the
            /// running world; false, changing nothing, for a row the world must start over for.
            pub(crate) fn set_setting(&mut self, key: &str, value: &Value) -> bool {
                match self {
                    $(Self::$world(state) => <$state>::set_setting(state, key, value),)*
                    Self::Pattern(state) => pattern_music::set_setting(state, key, value),
                }
            }
        }
    };
}

#[rustfmt::skip]
native_behaviors! {
    worlds {
        None("none", "none", "play", play::none::NoneState),
        Life("life", "life", "cellular", cellular::life::LifeState),
        Sequencer("sequencer", "sequencer", "play", play::sequencer::SequencerState),
        Keys("keys", "keys", "play", play::keys::KeysState),
        Looper("looper", "looper", "play", play::looper::LooperState),
        Brain("brain", "brain", "cellular", cellular::brain::BrainState),
        Cyclic("cyclic", "cyclic", "cellular", cellular::cyclic::CyclicState),
        ForestFire("forest_fire", "forest fire", "cellular", cellular::forest_fire::ForestFireState),
        PredatorPrey("predator_prey", "predator prey", "cellular", cellular::predator_prey::PredatorPreyState),
        Twinkle("twinkle", "twinkle", "cellular", cellular::twinkle::TwinkleState),
        Ant("ant", "ant", "cellular", cellular::ant::AntState),
        Bounce("bounce", "bounce", "motion", motion::bounce::BounceState),
        Bubbles("bubbles", "bubbles", "motion", motion::bubbles::BubblesState),
        Gravity("gravity", "gravity", "motion", motion::gravity::GravityState),
        Boids("boids", "boids", "motion", motion::boids::BoidsState),
        LavaLamp("lava_lamp", "lava lamp", "motion", motion::lava_lamp::LavaLampState),
        Orbit("orbit", "orbit", "motion", motion::orbit::OrbitState),
        SandRipples("sand_ripples", "sand ripples", "motion", motion::sand_ripples::SandRipplesState),
        FractalExplorer("fractal_explorer", "fractal explorer", "geometry", geometry::fractal_explorer::FractalExplorerState),
        MazeGrowth("maze_growth", "maze growth", "geometry", geometry::maze_growth::MazeGrowthState),
        Shapes("shapes", "shapes", "geometry", geometry::shapes::ShapesState),
        Ink("ink", "ink", "fields", fields::ink::InkState),
        Ising("ising", "ising", "fields", fields::ising::IsingState),
        Kuramoto("kuramoto", "kuramoto", "fields", fields::kuramoto::KuramotoState),
        Lightning("lightning", "lightning", "fields", fields::lightning::LightningState),
        Raindrops("raindrops", "raindrops", "fields", fields::raindrops::RaindropsState),
        ReactionDiffusion("reaction_diffusion", "reaction diffusion", "fields", fields::reaction_diffusion::ReactionDiffusionState),
        Rivers("rivers", "rivers", "fields", fields::rivers::RiversState),
        Wave("wave", "wave", "fields", fields::wave::WaveState),
        Cracks("cracks", "cracks", "growth", growth::cracks::CracksState),
        Coral("coral", "coral", "growth", growth::coral::CoralState),
        CrystalGrowth("crystal_growth", "crystal growth", "growth", growth::crystal_growth::CrystalGrowthState),
        Dla("dla", "dla", "growth", growth::dla::DlaState),
        Physarum("physarum", "physarum", "growth", growth::physarum::PhysarumState),
        Vines("vines", "vines", "growth", growth::vines::VinesState),
        Pong("pong", "pong", "games", games::pong::PongState),
        Blockout("blockout", "blockout", "games", games::blockout::BlockoutState),
    }
    patterns {
        Weave("weave", "weave", "play"),
        Polyrhythm("polyrhythm", "polyrhythm", "rhythm"),
        Breaks("breaks", "breaks", "rhythm"),
        Fills("fills", "fills", "rhythm"),
        Clave("clave", "clave", "rhythm"),
        Groove("groove", "groove", "rhythm"),
        Euclid("euclid", "euclid", "rhythm"),
        Ostinato("ostinato", "ostinato", "musical"),
        Motif("motif", "motif", "musical"),
        Canon("canon", "canon", "musical"),
        Chords("chords", "chords", "musical"),
        Contour("contour", "contour", "musical"),
        Cadence("cadence", "cadence", "musical"),
        Phrase("phrase", "phrase", "musical"),
    }
}

fn world_input<W: BehaviorWorld>(
    mut state: W,
    input: DeviceInput,
    context: &mut BehaviorContext,
) -> W {
    match input {
        DeviceInput::BehaviorAction(action) if action.action_type == CLEAR_GRID => {
            W::clear_grid(&mut state);
            state
        }
        input => W::on_input(state, input, context),
    }
}

pub fn get_native_behavior(id: &str) -> Option<NativeBehavior> {
    NativeBehavior::ALL
        .into_iter()
        .find(|behavior| behavior.id() == id)
}

pub fn list_native_behavior_ids() -> &'static [&'static str] {
    &NATIVE_BEHAVIOR_IDS
}

const NATIVE_BEHAVIOR_IDS: [&str; NativeBehavior::ALL.len()] = {
    let mut ids = [""; NativeBehavior::ALL.len()];
    let mut index = 0;
    while index < ids.len() {
        ids[index] = NativeBehavior::ALL[index].id();
        index += 1;
    }
    ids
};

impl NativeBehavior {
    pub fn on_input(
        self,
        state: NativeBehaviorState,
        input: DeviceInput,
        context: &mut BehaviorContext,
    ) -> Result<NativeBehaviorState, String> {
        self.check_state(&state)?;
        Ok(state.on_input(input, context))
    }

    pub fn on_tick(
        self,
        state: NativeBehaviorState,
        context: &mut BehaviorContext,
    ) -> Result<NativeBehaviorState, String> {
        self.check_state(&state)?;
        Ok(state.on_tick(context))
    }

    pub fn render_model(self, state: &NativeBehaviorState) -> Result<BehaviorRenderModel, String> {
        self.check_state(state)?;
        Ok(state.render_model())
    }

    pub fn serialize(self, state: &NativeBehaviorState) -> Result<Value, String> {
        self.check_state(state)?;
        state.serialize()
    }

    /// The behavior's settings rows, or none for a behavior without settings.
    pub fn config_menu(
        self,
        state: &NativeBehaviorState,
    ) -> Result<Option<Vec<BehaviorConfigItem>>, String> {
        self.check_state(state)?;
        let items = state.config_menu();
        Ok((!items.is_empty()).then_some(items))
    }
}

impl NativeBehaviorState {
    /// The level a Sequencer's tile `x`, `y` plays, for the OLED; None for every other behavior.
    pub fn tile_level_label(&self, x: usize, y: usize) -> Option<&'static str> {
        match self {
            NativeBehaviorState::Sequencer(state) => state.tile_level_label(x, y),
            _ => None,
        }
    }

    /// Whether Main turns the levels of a Sequencer's held tiles (Levels low/med/high); false for
    /// every other behavior.
    pub fn tile_levels_turn(&self) -> bool {
        matches!(self, NativeBehaviorState::Sequencer(state) if state.levels_turn())
    }

    /// Whether the running world can take `value`, fitted with `fit_setting`, for the settings
    /// row `key` without starting over; it changes nothing.
    pub fn takes_setting_in_place(&self, key: &str, value: &Value) -> bool {
        self.clone().set_setting(key, value)
    }

    /// True for a Looper that is overdubbing.
    pub fn records_outside_tiles(&self) -> bool {
        matches!(self, NativeBehaviorState::Looper(state)
            if state.mode == play::looper::LooperMode::Overdub)
    }

    /// `value` fitted to the settings row `key`: a number rounded to the row's step within its
    /// range, an option the row offers, or a bool; None when the behavior has no such row.
    pub fn fit_setting(&self, key: &str, value: &Value) -> Option<Value> {
        let row = self.config_menu().into_iter().find(|row| row.key == key)?;
        match row.item_type {
            BehaviorConfigItemType::Number => {
                let min = f64::from(row.min.unwrap_or(0));
                let max = f64::from(row.max.unwrap_or(127));
                let step = f64::from(row.step.unwrap_or(1).max(1));
                let number = (value.as_f64()? / step).round() * step;
                Some(Value::from(number.clamp(min, max) as i64))
            }
            BehaviorConfigItemType::Enum => {
                let option = value.as_str()?;
                row.options?
                    .iter()
                    .any(|offered| offered == option)
                    .then(|| Value::from(option))
            }
            BehaviorConfigItemType::Bool => value.as_bool().map(Value::Bool),
            BehaviorConfigItemType::Action => None,
        }
    }

    /// See `play::looper::record_outside_tile`; false for every other behavior.
    pub(crate) fn record_outside_tile(
        &mut self,
        tile: usize,
        press: Option<u8>,
        phase: StepPhase,
    ) -> bool {
        match self {
            NativeBehaviorState::Looper(state) => {
                play::looper::record_outside_tile(state, tile, press, phase)
            }
            _ => false,
        }
    }
}
