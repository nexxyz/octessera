use crate::native_menu::NativeSampleAvailability;

use super::super::{same_sample_path, NativeRunner};

impl NativeRunner {
    pub(in crate::native_runner) fn sample_availability(
        &self,
        instrument_slot: usize,
        sample_slot: usize,
    ) -> NativeSampleAvailability {
        self.sample_availability
            .get(instrument_slot)
            .and_then(|slots| slots.get(sample_slot))
            .copied()
            .unwrap_or(NativeSampleAvailability::Unknown)
    }

    pub(in crate::native_runner) fn set_sample_availability(
        &mut self,
        instrument_slot: usize,
        sample_slot: usize,
        availability: NativeSampleAvailability,
    ) {
        if let Some(slot) = self
            .sample_availability
            .get_mut(instrument_slot)
            .and_then(|slots| slots.get_mut(sample_slot))
        {
            *slot = availability;
        }
    }

    /// The (instrument, sample) slots whose sample path and availability `matches` takes.
    pub(in crate::native_runner) fn sample_slots_where(
        &self,
        matches: impl Fn(usize, &str, NativeSampleAvailability) -> bool,
    ) -> Vec<(usize, usize)> {
        let mut slots = Vec::new();
        for (instrument_slot, instrument) in self.instruments.iter().enumerate() {
            for (sample_slot, path) in instrument.sample_paths.iter().enumerate() {
                let availability = self.sample_availability(instrument_slot, sample_slot);
                if path
                    .as_deref()
                    .is_some_and(|path| matches(instrument_slot, path, availability))
                {
                    slots.push((instrument_slot, sample_slot));
                }
            }
        }
        slots
    }

    /// Marks the slots, which come in instrument order, and returns their instruments.
    pub(in crate::native_runner) fn mark_sample_slots(
        &mut self,
        slots: &[(usize, usize)],
        availability: NativeSampleAvailability,
    ) -> Vec<usize> {
        for (instrument_slot, sample_slot) in slots {
            self.set_sample_availability(*instrument_slot, *sample_slot, availability);
        }
        instruments_of(slots)
    }

    pub(in crate::native_runner) fn mark_sample_unavailable_from_error(
        &mut self,
        error: &crate::protocol::RuntimeErrorFacts,
    ) -> Vec<usize> {
        if error.domain != crate::RuntimeErrorDomain::Sample {
            return Vec::new();
        }
        let Some(failed_path) = error
            .message
            .as_deref()
            .and_then(crate::SampleLoadError::path_in_message)
        else {
            return Vec::new();
        };
        let failed = self.sample_slots_where(|_, path, availability| {
            availability != NativeSampleAvailability::Unavailable
                && same_sample_path(path, failed_path)
        });
        self.mark_sample_slots(&failed, NativeSampleAvailability::Unavailable)
    }

    pub(in crate::native_runner) fn preserve_sample_availability_from(
        &mut self,
        source: &NativeRunner,
    ) {
        for instrument_slot in 0..self.instruments.len() {
            for sample_slot in 0..self.instruments[instrument_slot].sample_paths.len() {
                let same_path = self
                    .current_sample_path(instrument_slot, sample_slot)
                    .zip(source.current_sample_path(instrument_slot, sample_slot))
                    .is_some_and(|(left, right)| same_sample_path(left, right));
                let availability = if same_path {
                    source.sample_availability(instrument_slot, sample_slot)
                } else {
                    NativeSampleAvailability::Unknown
                };
                self.set_sample_availability(instrument_slot, sample_slot, availability);
            }
        }
    }
}

pub(in crate::native_runner) fn instruments_of(slots: &[(usize, usize)]) -> Vec<usize> {
    let mut instruments = slots
        .iter()
        .map(|(instrument_slot, _)| *instrument_slot)
        .collect::<Vec<_>>();
    instruments.dedup();
    instruments
}
