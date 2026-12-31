use super::super::offered_choices::row_bounded_by;
use super::super::target_curve::target_curve;
use super::super::timing_rows::{timing_group, TimingSection};
use super::super::{NativeParamBinding, NativeRunner, Value};
use super::process_application::{
    apply_composed_audio_commands, apply_persistent_modulation_values,
};
#[cfg(test)]
pub(in crate::native_runner) use super::process_audio::materialize_endpoint;
pub(in crate::native_runner) use super::process_sources::ModulationProcessState;
use super::process_values::held_played_value;
use super::source::ModulationSourceId;
use super::tempo::{is_tempo_key, TEMPO_KEYS};
use std::collections::{BTreeMap, BTreeSet};

/// The fixed rows of the timing Mode a bus, master, Play FX or instrument Vibrato key names, under
/// their full keys: a Mode back to Hz or ms lands a value held there.
pub(in crate::native_runner) fn fixed_rows_of_mode_key(
    key: &str,
) -> impl Iterator<Item = String> + '_ {
    let slot = super::super::fx_param_specs::fx_slot_param_key(key)
        .map(|(fx_type, field)| (TimingSection::Fx, fx_type, field));
    let play = || {
        super::super::play_fx::config::play_fx_param_key(key)
            .map(|(fx_type, field)| (TimingSection::PlayFx, fx_type, field))
    };
    let vibrato = || {
        let (_, field) = super::keys::parse_instrument_binding_key(key)?;
        let field = field.strip_prefix("vibrato.")?;
        Some((TimingSection::Instrument, "vibrato", field))
    };
    slot.or_else(play)
        .or_else(vibrato)
        .and_then(|(section, fx_type, field)| {
            let group =
                timing_group(section, fx_type, field).filter(|group| group.mode == field)?;
            Some((&key[..key.len() - field.len()], group))
        })
        .into_iter()
        .flat_map(|(prefix, group)| {
            group
                .fixed
                .iter()
                .map(move |fixed| format!("{prefix}{fixed}"))
        })
}

impl ModulationProcessState {
    fn process(
        &mut self,
        runner: &mut NativeRunner,
        force: bool,
        dirty_only: bool,
        mark_persistent_dirty: bool,
    ) {
        let full_recomposition = !dirty_only || force;
        if !full_recomposition && self.dirty_persistent_keys.is_empty() {
            self.process_transient(runner);
            return;
        }
        let dirty_keys = if full_recomposition {
            self.active_keys()
                .into_iter()
                .chain(self.dirty_keys.iter().cloned())
                .collect()
        } else {
            std::mem::take(&mut self.dirty_keys)
        };
        let dirty_persistent_keys = if full_recomposition {
            dirty_keys
                .iter()
                .cloned()
                .chain(self.dirty_persistent_keys.iter().cloned())
                .collect()
        } else {
            std::mem::take(&mut self.dirty_persistent_keys)
        };
        if full_recomposition {
            self.dirty_keys.clear();
            self.dirty_persistent_keys.clear();
        }
        let endpoints = dirty_keys
            .iter()
            .filter_map(|key| self.key_endpoint(key))
            .collect::<BTreeSet<_>>();
        let mut transient_endpoints = BTreeSet::new();
        let mut lfo_sums = Vec::new();
        let mut resolved = BTreeMap::<String, (NativeParamBinding, Value)>::new();
        let mut audio_values = BTreeMap::<String, f64>::new();
        for key in &dirty_keys {
            let sources = self.key_sources(key);
            if let Some(held) = sources.held {
                let value = held_played_value(held);
                audio_values.insert(key.clone(), value);
                resolved.insert(key.clone(), (held.0.clone(), Value::from(value)));
            }
            if let Some((binding, normalized)) = sources.choice {
                let curve = target_curve(key);
                let offered = runner.binding_as_offered(binding);
                let value =
                    super::value::quantize_binding_value(normalized as f32, &offered, curve);
                resolved.insert(key.clone(), (binding.clone(), value));
            }
            if let Some(lfo) = sources.lfo {
                lfo_sums.push((key.as_str(), lfo));
            }
        }
        let changed_keys = apply_persistent_modulation_values(
            runner,
            &resolved,
            &dirty_persistent_keys,
            mark_persistent_dirty,
        );

        let mut tempo_lfo = Vec::new();
        for (key, lfo) in lfo_sums {
            let held = audio_values.get(key).copied();
            let value = self.lfo_sum_value(runner, key, held, lfo);
            if is_tempo_key(key) {
                tempo_lfo.push((key, value));
            }
            audio_values.insert(key.into(), value);
            if let Some(endpoint) = self.key_endpoint(key) {
                transient_endpoints.insert(endpoint);
            }
        }
        for key in TEMPO_KEYS {
            if full_recomposition || dirty_keys.contains(key) {
                let value = tempo_lfo.iter().find(|(lfo_key, _)| *lfo_key == key);
                runner.set_tempo_lfo(key, value.map(|(_, value)| *value));
            }
        }
        apply_composed_audio_commands(
            self,
            runner,
            super::process_application::ComposedAudioApplication {
                endpoints,
                transient_endpoints: &transient_endpoints,
                audio_values: &audio_values,
                resolved: &resolved,
                changed_keys: &changed_keys,
                force,
            },
        );
        let redirtied = changed_keys
            .iter()
            .filter_map(|key| {
                key.strip_prefix("instruments.")?
                    .strip_suffix(".type")
                    .map(|index| format!("instruments.{index}."))
            })
            .chain(
                changed_keys
                    .iter()
                    .flat_map(|key| fixed_rows_of_mode_key(key)),
            )
            .chain(changed_keys.iter().filter_map(|key| row_bounded_by(key)))
            .collect::<Vec<_>>();
        if !redirtied.is_empty() {
            for prefix in &redirtied {
                self.mark_source_keys_under_dirty(prefix);
            }
            self.process(runner, false, true, mark_persistent_dirty);
        }
    }

    fn active_keys(&self) -> BTreeSet<String> {
        self.source_keys.keys().cloned().collect()
    }

    fn clear_lfo_audio(&mut self, runner: &mut NativeRunner) {
        self.clear_lfo_sources();
        self.process(runner, false, false, false);
    }

    fn invalidate_cache(&mut self) {
        self.audio_commands.clear();
    }
}

impl NativeRunner {
    pub(in crate::native_runner) fn set_runtime_source_input(
        &mut self,
        source: ModulationSourceId,
        binding: NativeParamBinding,
        normalized: f64,
    ) -> bool {
        let mut state = std::mem::take(&mut self.modulation_process);
        let changed = state.set_sample(self, source, binding, normalized);
        self.modulation_process = state;
        changed
    }

    pub(in crate::native_runner) fn clear_runtime_source_input(
        &mut self,
        source: ModulationSourceId,
    ) -> bool {
        self.modulation_process.clear_source(source)
    }

    /// A manual edit of `key` (menu, Aux, fader) has applied: it drops the sources holding the
    /// key. True when an LFO still rides it, so the recomposition already sent the new value.
    pub(in crate::native_runner) fn rebase_and_recompose_modulation_key(
        &mut self,
        key: &str,
    ) -> bool {
        self.let_go_of_keys(&[key.into()])
    }

    /// An edit that sets several rows at once (a pick, a load, a reset, new defaults) has applied:
    /// every held source on a row it `sets` lets go until it moves, as for an edit of that row
    /// alone, so none restores its old value. Rows are named by what follows `prefix` in their key.
    pub(in crate::native_runner) fn let_go_of_rows(
        &mut self,
        prefix: &str,
        sets: impl Fn(&str) -> bool,
    ) {
        let mut keys = self.modulation_process.keys_under(prefix);
        keys.retain(|key| sets(&key[prefix.len()..]));
        self.let_go_of_keys(&keys);
    }

    fn let_go_of_keys(&mut self, keys: &[String]) -> bool {
        let mut state = std::mem::take(&mut self.modulation_process);
        let mut lfo = false;
        for key in keys {
            lfo |= state.yield_key_to_edit(key);
        }
        if !state.dirty_keys.is_empty() || !state.dirty_persistent_keys.is_empty() {
            state.process(self, false, true, false);
        }
        self.modulation_process = state;
        lfo
    }

    /// An instrument changed type: the sources holding its fields, skipped while it was another
    /// type, land their values now instead of at the next full recomposition.
    pub(in crate::native_runner) fn land_held_instrument_values(&mut self, index: usize) {
        self.land_held_values_under(&format!("instruments.{index}."));
    }

    /// The sources holding keys under `prefix` land their values now.
    pub(in crate::native_runner) fn land_held_values_under(&mut self, prefix: &str) {
        self.modulation_process.mark_source_keys_under_dirty(prefix);
        if let Err(error) = self.process_dirty_modulation_step(false) {
            self.show_modulation_unavailable(&error);
        }
    }

    pub(in crate::native_runner) fn refresh_xy_runtime_sources(&mut self) {
        let _ = self.set_xy_runtime_sources([self.xy.touch.x, self.xy.touch.y]);
    }

    pub(in crate::native_runner) fn resample_xy_runtime_sources(&mut self) {
        let _ = self.resample_xy_runtime_sources_at(std::time::Instant::now(), false);
    }

    pub(in crate::native_runner) fn resample_xy_runtime_sources_at(
        &mut self,
        now: std::time::Instant,
        force: bool,
    ) -> bool {
        self.retarget_xy_runtime_sources_at(now, force)
    }

    pub(in crate::native_runner) fn set_xy_runtime_sources(
        &mut self,
        normalized: [f32; 2],
    ) -> bool {
        self.set_xy_runtime_sources_with(normalized, XyTake::WhileTouched)
    }

    pub(in crate::native_runner) fn set_xy_runtime_sources_forced(
        &mut self,
        normalized: [f32; 2],
    ) -> bool {
        self.set_xy_runtime_sources_with(normalized, XyTake::Always)
    }

    /// A glide step moves only the XY sources that still hold their key: a later edit that took
    /// the key keeps it until the next press.
    pub(in crate::native_runner) fn glide_xy_runtime_sources(
        &mut self,
        normalized: [f32; 2],
    ) -> bool {
        self.set_xy_runtime_sources_with(normalized, XyTake::Never)
    }

    /// Sets the XY sources to `normalized`; one whose setting is not smooth goes to where its axis
    /// glides at once, so no value nobody tapped plays on the way.
    fn set_xy_runtime_sources_with(&mut self, normalized: [f32; 2], take: XyTake) -> bool {
        let take = match take {
            XyTake::Always => true,
            XyTake::WhileTouched => self.xy.touch.active,
            XyTake::Never => false,
        };
        let mut changed = false;
        let glides = [&self.xy.x_glide, &self.xy.y_glide]
            .map(|glide| glide.as_ref().map(|glide| glide.target));
        for (source, binding, normalized, target) in [
            (
                ModulationSourceId::play_x(),
                self.xy.x_binding.clone(),
                normalized[0],
                glides[0],
            ),
            (
                ModulationSourceId::play_y(),
                self.xy.y_binding.clone(),
                normalized[1],
                glides[1],
            ),
        ] {
            if let Some(binding) = binding {
                let normalized = match target {
                    Some(target) if !super::target::glides(&binding.key) => target,
                    _ => normalized,
                };
                if take || self.modulation_process.has_source(source) {
                    changed |=
                        self.set_runtime_source_input(source, binding, f64::from(normalized));
                }
            } else {
                changed |= self.clear_runtime_source_input(source);
            }
        }
        changed
    }

    #[cfg(test)]
    pub(in crate::native_runner) fn transient_lfo_overlay_for_key(&self, key: &str) -> bool {
        self.modulation_process.overlay_for_key(key)
    }

    /// The edit itself applied; only its modulation could not be recomposed.
    pub(in crate::native_runner) fn show_modulation_unavailable(&mut self, error: &str) {
        self.show_toast(format!("Modulation unavailable: {error}"));
    }

    pub(in crate::native_runner) fn process_modulation_step(
        &mut self,
        force: bool,
    ) -> Result<(), String> {
        #[cfg(test)]
        {
            self.modulation_process_calls = self.modulation_process_calls.saturating_add(1);
        }
        let mut state = std::mem::take(&mut self.modulation_process);
        state.sync_lfos(self)?;
        state.process(self, force, false, false);
        self.modulation_process = state;
        Ok(())
    }

    pub(in crate::native_runner) fn process_dirty_modulation_step(
        &mut self,
        mark_persistent_dirty: bool,
    ) -> Result<(), String> {
        let mut state = std::mem::take(&mut self.modulation_process);
        let lfos_changed = state.sync_lfos(self)?;
        if !lfos_changed && state.dirty_keys.is_empty() && state.dirty_persistent_keys.is_empty() {
            self.modulation_process = state;
            return Ok(());
        }
        #[cfg(test)]
        {
            self.modulation_process_calls = self.modulation_process_calls.saturating_add(1);
        }
        state.process(self, false, true, mark_persistent_dirty);
        self.modulation_process = state;
        Ok(())
    }

    #[cfg(test)]
    pub(in crate::native_runner) fn recompose_lfo_audio(
        &mut self,
        force: bool,
    ) -> Result<(), String> {
        self.process_modulation_step(force)
    }

    pub(in crate::native_runner) fn clear_lfo_audio(&mut self) {
        let mut state = std::mem::take(&mut self.modulation_process);
        state.clear_lfo_audio(self);
        self.modulation_process = state;
    }

    pub(in crate::native_runner) fn invalidate_lfo_audio_cache(&mut self) {
        self.modulation_process.invalidate_cache();
    }

    pub(in crate::native_runner) fn advance_global_lfo_audio(&mut self) -> Result<(), String> {
        let mut phase_changed = self.start_lfo_sub_pulses();
        for lfo in &mut self.link_lfos {
            let period = crate::timing_units::lfo_period_pulses(&lfo.period).max(1);
            let phase = (lfo.phase_pulses + 1) % period;
            phase_changed |= lfo.enabled && lfo.target.is_some() && phase != lfo.phase_pulses;
            lfo.phase_pulses = phase;
        }
        if !phase_changed {
            return Ok(());
        }
        self.process_dirty_modulation_step(false)
    }
}

/// When setting the XY sources may create one that does not hold its key now.
enum XyTake {
    Always,
    WhileTouched,
    Never,
}
