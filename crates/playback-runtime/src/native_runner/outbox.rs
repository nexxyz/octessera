use crate::protocol::{RuntimeAudioCommand, RuntimePlatformEffect};
use std::collections::BTreeMap;

mod coalescing;
#[cfg(test)]
mod generation_tests;
mod momentary_epochs;
#[cfg(test)]
mod momentary_tests;
#[cfg(test)]
mod sample_generation_tests;
mod sound_owner;
#[cfg(test)]
mod tests;

use sound_owner::SoundOwner;

#[derive(Clone, Default)]
pub(super) struct NativeRunnerOutbox {
    platform_effects: Vec<RuntimePlatformEffect>,
    audio_commands: Vec<RuntimeAudioCommand>,
    full_audio_generation: u64,
    owner_generations: BTreeMap<SoundOwner, u64>,
    momentary_epoch: u64,
    momentary_epoch_wrapped: bool,
    active_momentary_epochs: BTreeMap<String, u64>,
}

impl NativeRunnerOutbox {
    pub(super) fn push_platform_effect(&mut self, effect: RuntimePlatformEffect) {
        let RuntimePlatformEffect::AudioCommand { command } = effect else {
            self.platform_effects.push(effect);
            return;
        };
        let command = self.stamp_audio_command(command);
        self.drop_replaced_sample_preview(&command);
        coalescing::push_platform_audio_command(
            &mut self.platform_effects,
            command,
            &self.active_momentary_epochs,
        );
    }

    pub(super) fn stamp_platform_effect(
        &mut self,
        effect: RuntimePlatformEffect,
    ) -> RuntimePlatformEffect {
        match effect {
            RuntimePlatformEffect::AudioCommand { command } => {
                RuntimePlatformEffect::AudioCommand {
                    command: self.stamp_audio_command(command),
                }
            }
            effect => effect,
        }
    }

    pub(super) fn push_audio_command(&mut self, command: RuntimeAudioCommand) {
        let command = self.stamp_audio_command(command);
        self.drop_replaced_sample_preview(&command);
        coalescing::push_audio_command(
            &mut self.audio_commands,
            command,
            &self.active_momentary_epochs,
        );
    }

    /// A new sample preview takes the place of one still queued.
    fn drop_replaced_sample_preview(&mut self, command: &RuntimeAudioCommand) {
        if matches!(command, RuntimeAudioCommand::SamplePreview { .. }) {
            self.audio_commands
                .retain(|queued| !matches!(queued, RuntimeAudioCommand::SamplePreview { .. }));
            self.platform_effects.retain(|queued| {
                !matches!(
                    queued,
                    RuntimePlatformEffect::AudioCommand {
                        command: RuntimeAudioCommand::SamplePreview { .. }
                    }
                )
            });
        }
    }

    fn stamp_audio_command(&mut self, mut command: RuntimeAudioCommand) -> RuntimeAudioCommand {
        let owner = SoundOwner::of(&command);
        let replaced = SoundOwner::replaced_by(&command);
        match &mut command {
            RuntimeAudioCommand::SetAudioConfig {
                revision,
                generation,
                ..
            } => {
                let requested = if *generation == 0 {
                    *revision
                } else {
                    *generation
                };
                self.full_audio_generation = self.full_audio_generation.max(requested);
                self.owner_generations.clear();
                *generation = self.full_audio_generation;
            }
            RuntimeAudioCommand::SetDspConfig { generation, .. }
            | RuntimeAudioCommand::SetMasterVolume { generation, .. } => {
                self.full_audio_generation = self.full_audio_generation.max(*generation);
                *generation = self.full_audio_generation;
            }
            RuntimeAudioCommand::SetInstrumentSlot { generation, .. }
            | RuntimeAudioCommand::SetFxBusSlot { generation, .. }
            | RuntimeAudioCommand::SetGlobalFxSlot { generation, .. } => {
                *generation = self.replacement_generation(replaced, *generation);
            }
            RuntimeAudioCommand::SetInstrumentMixer { generation, .. }
            | RuntimeAudioCommand::SetVoiceParam { generation, .. }
            | RuntimeAudioCommand::SetFxBusMixer { generation, .. }
            | RuntimeAudioCommand::SetFxBusParam { generation, .. }
            | RuntimeAudioCommand::SetGlobalFxParam { generation, .. } => {
                if let Some(owner) = owner {
                    *generation = self.scalar_generation(owner, *generation);
                }
            }
            RuntimeAudioCommand::MomentaryFxStart { id, epoch, .. } => {
                *epoch = self.resolve_momentary_start_epoch(*epoch);
                self.active_momentary_epochs.insert(id.clone(), *epoch);
            }
            RuntimeAudioCommand::MomentaryFxUpdate { id, epoch, .. } => {
                *epoch = self.momentary_epoch_of(id, *epoch);
            }
            RuntimeAudioCommand::MomentaryFxStop { id, epoch } => {
                *epoch = self.momentary_epoch_of(id, *epoch);
                if self.active_momentary_epochs.get(id) == Some(epoch) {
                    self.active_momentary_epochs.remove(id);
                }
            }
            RuntimeAudioCommand::SamplePreview { .. } => {}
        }
        command
    }

    /// The newest generation `owner` has given out; it starts from the last full config's.
    fn owner_generation(&self, owner: SoundOwner) -> u64 {
        self.owner_generations
            .get(&owner)
            .copied()
            .unwrap_or(self.full_audio_generation)
    }

    /// A value plays on whatever its owner is now, so it goes out under the owner's generation.
    fn scalar_generation(&mut self, owner: SoundOwner, requested: u64) -> u64 {
        let current = self.owner_generation(owner);
        if requested > current {
            self.owner_generations.insert(owner, requested);
        }
        current.max(requested)
    }

    /// A structural change is newer than everything sent before to each of the `owners` it
    /// replaces.
    fn replacement_generation(&mut self, owners: [Option<SoundOwner>; 2], requested: u64) -> u64 {
        let next = owners.into_iter().flatten().fold(requested, |next, owner| {
            next.max(self.owner_generation(owner).saturating_add(1))
        });
        for owner in owners.into_iter().flatten() {
            self.owner_generations.insert(owner, next);
        }
        next
    }
}

impl NativeRunnerOutbox {
    pub(super) fn drain_platform_effects(&mut self) -> Vec<RuntimePlatformEffect> {
        std::mem::take(&mut self.platform_effects)
    }

    /// Every waiting Panic, as one, taken out of the other platform effects so it goes out first,
    /// before them.
    pub(super) fn take_midi_panic(&mut self) -> Option<RuntimePlatformEffect> {
        let waiting = self.platform_effects.len();
        self.platform_effects
            .retain(|effect| !matches!(effect, RuntimePlatformEffect::MidiPanic));
        (self.platform_effects.len() < waiting).then_some(RuntimePlatformEffect::MidiPanic)
    }

    pub(super) fn drain_audio_commands(&mut self) -> Vec<RuntimeAudioCommand> {
        std::mem::take(&mut self.audio_commands)
    }

    pub(super) fn has_platform_effects(&self) -> bool {
        !self.platform_effects.is_empty()
    }

    pub(super) fn has_audio_commands(&self) -> bool {
        !self.audio_commands.is_empty()
    }
}
