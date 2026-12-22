//! What the audio output tells the source about itself: that it renders faster than real time,
//! and when a write of its came too late.
use super::EngineSource;

impl EngineSource {
    /// Rendering faster than real time, as the headless session does: a block's wall-clock time
    /// is then no load, so CPU Guard Auto never follows it.
    pub fn set_renders_offline(&mut self) {
        self.renders_offline = true;
    }

    /// The output starts asking for audio, `underran` when its last write came too late. CPU
    /// Guard takes that dropout as a miss, like a missed quantum, of what played when the last
    /// call began: a config that arrived during that call with a patch load or a CPU Guard change
    /// does not inherit the old sound's dropout.
    pub fn begin_output_callback(&mut self, underran: bool) {
        if underran {
            self.engine.note_audio_miss_since(self.output_restarts);
        }
        self.output_restarts = self.engine.auto_budget_restarts();
    }
}

#[cfg(test)]
mod tests;
