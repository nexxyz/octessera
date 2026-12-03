use playback_runtime::oled_frame::{
    OledPresentationInput, OledPresentationMetrics, OledRuntimeErrorMetadata, OledSplash,
};
use playback_runtime::PresentationScene;

/// The first OLED frame that showed each of the study's two Cutoff plateaus.
#[derive(Default)]
pub(crate) struct CutoffFrames {
    targets: Option<[u16; 2]>,
    acceptances: [Option<(u64, u16)>; 2],
}

impl CutoffFrames {
    pub(crate) fn set_targets(&mut self, targets: [u16; 2]) {
        self.targets = (targets[0] != targets[1]).then_some(targets);
        self.acceptances = [None, None];
    }

    pub(crate) fn acceptances(&self) -> Option<[(u64, u16); 2]> {
        Some([self.acceptances[0]?, self.acceptances[1]?])
    }

    pub(crate) fn displayed_cutoff(
        &self,
        scene: &PresentationScene,
        metrics: &OledPresentationMetrics,
        error: &Option<OledRuntimeErrorMetadata>,
    ) -> Option<u16> {
        self.targets?;
        let presentation = scene.oled_presentation_input(metrics.clone(), error.clone());
        visible_cutoff_display_value(&presentation)
    }

    pub(crate) fn record_frame(
        &mut self,
        cutoff_value: Option<u16>,
        receipt: &crate::render_loop_queue::NativeSceneCompletion,
    ) {
        if receipt.result.is_err() {
            return;
        }
        let (Some(value), Some(revision)) = (cutoff_value, receipt.frame_revision) else {
            return;
        };
        let Some(index) = self
            .targets
            .and_then(|targets| targets.iter().position(|target| *target == value))
        else {
            return;
        };
        self.acceptances[index].get_or_insert((revision, value));
    }
}

fn visible_cutoff_display_value(presentation: &OledPresentationInput) -> Option<u16> {
    if presentation.display.off
        || presentation.display.splash != OledSplash::None
        || presentation.display.editing
        || !presentation.display.title.contains("Filter")
        || presentation.runtime_error.is_some()
    {
        return None;
    }
    let row = presentation.selected_row?;
    let line = presentation.display.lines.get(row)?;
    if !line.contains("Cutoff") {
        return None;
    }
    line.split_whitespace()
        .last()?
        .parse::<u16>()
        .ok()
        .filter(|value| *value <= 255)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render_loop_queue::NativeSceneCompletion;
    use playback_runtime::oled_frame::OledDisplayInput;

    #[test]
    fn cutoff_rows_hidden_by_overlays_or_wrong_focus_are_not_evidence() {
        let mut presentation = OledPresentationInput {
            display: OledDisplayInput {
                title: "../Synth/Filter".into(),
                lines: vec!["1-Cutoff 140".into()],
                ..OledDisplayInput::default()
            },
            selected_row: Some(0),
            ..OledPresentationInput::default()
        };
        assert_eq!(visible_cutoff_display_value(&presentation), Some(140));

        presentation.runtime_error = Some(Default::default());
        assert_eq!(visible_cutoff_display_value(&presentation), None);
        presentation.runtime_error = None;
        presentation.display.splash = OledSplash::Sleep;
        assert_eq!(visible_cutoff_display_value(&presentation), None);
        presentation.display.splash = OledSplash::None;
        presentation.display.off = true;
        assert_eq!(visible_cutoff_display_value(&presentation), None);
        presentation.display.off = false;
        presentation.display.title = "/Shape/Instruments/I1: synth/Synth/Osc 1".into();
        assert_eq!(visible_cutoff_display_value(&presentation), None);
        presentation.display.title = "/Shape/Instruments/I1: synth/Synth/Filter".into();
        presentation.display.editing = true;
        assert_eq!(visible_cutoff_display_value(&presentation), None);
        presentation.display.editing = false;
        presentation.selected_row = None;
        assert_eq!(visible_cutoff_display_value(&presentation), None);
    }

    #[test]
    fn cutoff_revision_evidence_requires_successful_matching_native_frames() {
        let mut frames = CutoffFrames::default();
        frames.set_targets([140, 141]);
        let failed = NativeSceneCompletion {
            generation: 1,
            result: Err("OLED write failed".into()),
            frame_revision: None,
        };
        let unrelated = NativeSceneCompletion {
            generation: 2,
            result: Ok(()),
            frame_revision: Some(20),
        };
        frames.record_frame(Some(140), &failed);
        frames.record_frame(Some(139), &unrelated);
        assert!(frames.acceptances().is_none());

        let first = NativeSceneCompletion {
            generation: 3,
            result: Ok(()),
            frame_revision: Some(21),
        };
        let second = NativeSceneCompletion {
            generation: 4,
            result: Ok(()),
            frame_revision: Some(22),
        };
        frames.record_frame(Some(140), &first);
        frames.record_frame(Some(141), &second);
        frames.record_frame(Some(140), &unrelated);
        assert_eq!(frames.acceptances(), Some([(21, 140), (22, 141)]));
    }
}
