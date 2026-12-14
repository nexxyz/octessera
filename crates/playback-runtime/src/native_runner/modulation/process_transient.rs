use super::super::NativeRunner;
use super::process_application::{apply_composed_audio_commands, ComposedAudioApplication};
use super::process_sources::ModulationProcessState;
use super::process_values::held_played_value;
use super::tempo::{is_tempo_key, TEMPO_KEYS};
use std::collections::{BTreeMap, BTreeSet};

impl ModulationProcessState {
    /// A step in which only LFOs moved: their keys play again on top of what the held sources
    /// hold. Nothing held changed, so nothing is saved, shown on a row or applied to a behavior.
    pub(super) fn process_transient(&mut self, runner: &mut NativeRunner) {
        let dirty_keys = std::mem::take(&mut self.dirty_keys);
        let mut endpoints = BTreeSet::new();
        let mut lfo_endpoints = BTreeSet::new();
        let mut audio_values = BTreeMap::new();
        let mut tempo_lfo = Vec::new();
        for key in &dirty_keys {
            let Some(endpoint) = self.key_endpoint(key) else {
                continue;
            };
            let sources = self.key_sources(key);
            let held = sources.held.map(held_played_value);
            let played = match sources.lfo {
                Some(lfo) => {
                    lfo_endpoints.insert(endpoint.clone());
                    let value = self.lfo_sum_value(runner, key, held, lfo);
                    if is_tempo_key(key) {
                        tempo_lfo.push((key.as_str(), value));
                    }
                    Some(value)
                }
                None => held,
            };
            if let Some(value) = played {
                audio_values.insert(key.clone(), value);
            }
            endpoints.insert(endpoint);
        }
        for key in TEMPO_KEYS {
            if dirty_keys.contains(key) {
                let value = tempo_lfo.iter().find(|(lfo_key, _)| *lfo_key == key);
                runner.set_tempo_lfo(key, value.map(|(_, value)| *value));
            }
        }
        apply_composed_audio_commands(
            self,
            runner,
            ComposedAudioApplication {
                endpoints,
                transient_endpoints: &lfo_endpoints,
                audio_values: &audio_values,
                resolved: &BTreeMap::new(),
                changed_keys: &BTreeSet::new(),
                force: false,
            },
        );
    }
}
