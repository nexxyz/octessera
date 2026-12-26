use crate::audio_output_watch::{OutputCheck, OutputWatch};

/// The one output the engine plays on, and the device picked in `Audio Out`; `None` names the
/// system default. `open` opens a device in silence and returns what starts it, so the old output
/// is gone before the new one pulls the engine.
pub(crate) struct OutputPlayer<T> {
    output: Option<T>,
    picked: Option<String>,
    playing: Option<String>,
    watch: OutputWatch,
}

impl<T> OutputPlayer<T> {
    pub(crate) fn new(picked: Option<String>) -> Self {
        let mut watch = OutputWatch::default();
        watch.set_lost(true);
        Self {
            output: None,
            picked,
            playing: None,
            watch,
        }
    }

    pub(crate) fn picked(&self) -> Option<&str> {
        self.picked.as_deref()
    }

    pub(crate) fn playing(&self) -> Option<&str> {
        self.playing.as_deref()
    }

    pub(crate) fn check(&mut self, pulls: u64) -> OutputCheck {
        if self.output.is_none() {
            return OutputCheck::Unchanged;
        }
        self.watch.check(pulls)
    }

    /// Plays the picked device, or the system default while that one does not open. A healthy
    /// output that is already right is left alone. `true` when a lost output was replaced.
    pub(crate) fn play_picked<S: FnOnce() -> T>(
        &mut self,
        mut open: impl FnMut(Option<&str>) -> Result<S, String>,
    ) -> Result<bool, String> {
        if self.already_plays(self.picked()) {
            return Ok(false);
        }
        match self.switch_to(self.picked.clone(), &mut open) {
            Err(_) if self.already_plays(None) => Ok(false),
            Err(_) if self.picked.is_some() => self.switch_to(None, open),
            result => result,
        }
    }

    /// Moves the sound to `device`; one that does not open changes neither the pick nor a healthy
    /// output. The system default always opens again, as the computer may have a new one by now.
    pub(crate) fn pick<S: FnOnce() -> T>(
        &mut self,
        device: Option<String>,
        open: impl FnMut(Option<&str>) -> Result<S, String>,
    ) -> Result<bool, String> {
        let stays = device.is_some() && self.already_plays(device.as_deref());
        let replaced_lost = !stays && self.switch_to(device.clone(), open)?;
        self.picked = device;
        Ok(replaced_lost)
    }

    pub(crate) fn switch_to<S: FnOnce() -> T>(
        &mut self,
        device: Option<String>,
        mut open: impl FnMut(Option<&str>) -> Result<S, String>,
    ) -> Result<bool, String> {
        let was_lost = self.watch.is_lost();
        if was_lost {
            self.output = None;
            self.playing = None;
        }
        let start = open(device.as_deref())?;
        self.output = None;
        self.output = Some(start());
        self.playing = device;
        self.watch.set_lost(false);
        Ok(was_lost)
    }

    fn already_plays(&self, device: Option<&str>) -> bool {
        !self.watch.is_lost() && self.playing() == device
    }

    /// Forgets the pick, as Factory System does; `play_picked` then moves the sound.
    pub(crate) fn forget_pick(&mut self) {
        self.picked = None;
    }
}

#[cfg(test)]
mod tests;
