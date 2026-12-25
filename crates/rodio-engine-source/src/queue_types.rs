use crate::EngineEvent;
use std::fmt::{Display, Formatter};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum QueueEventClass {
    Emergency,
    Musical,
    StructuralBarrier,
    StructuralNonRetiring,
    StructuralRetiring,
}

impl QueueEventClass {
    pub(crate) fn from_event(event: &EngineEvent) -> Self {
        event_route(event).1
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QueueSendError {
    Full { queue: QueueKind },
    Disconnected { queue: QueueKind },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueueKind {
    Musical,
    Structural,
    Latest,
    Preview,
    Emergency,
}

impl QueueSendError {
    pub(crate) fn full(queue: QueueKind) -> Self {
        Self::Full { queue }
    }

    pub(crate) fn disconnected(queue: QueueKind) -> Self {
        Self::Disconnected { queue }
    }
}

impl Display for QueueSendError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Full {
                queue: QueueKind::Musical,
            } => f.write_str("musical audio event queue is full"),
            Self::Full {
                queue: QueueKind::Structural,
            } => f.write_str("structural audio event queue is full"),
            Self::Full { queue } => write!(f, "{queue:?} audio event lane is full"),
            Self::Disconnected { queue } => write!(f, "{queue:?} audio event lane disconnected"),
        }
    }
}

impl std::error::Error for QueueSendError {}

/// The lane every event crosses to the audio thread on and how the drain orders it, in one
/// exhaustive list so a new event has to pick both. Musical events are fenced: an AllNotesOff
/// discards every musical event sent before it that the audio thread has not taken yet, a Cc or a
/// TempoAnchor as much as a note. Latest, preview and structural events pass the fence.
pub(crate) fn event_route(event: &EngineEvent) -> (QueueKind, QueueEventClass) {
    use EngineEvent as E;
    match event {
        E::AllNotesOff => (QueueKind::Emergency, QueueEventClass::Emergency),
        E::NoteOn { .. }
        | E::TileHit { .. }
        | E::PadRelease { .. }
        | E::NoteOff { .. }
        | E::Cc { .. }
        | E::TempoAnchor { .. } => (QueueKind::Musical, QueueEventClass::Musical),
        E::SetMasterVolume { .. }
        | E::SetDspConfig { .. }
        | E::SetVoiceStealingMode { .. }
        | E::SetInstrumentMixer { .. }
        | E::SetFxBusMixer { .. }
        | E::SetSynthParam { .. }
        | E::SetFmParam { .. }
        | E::SetPluckParam { .. }
        | E::SetDrumParam { .. }
        | E::SetSampleBankParam { .. }
        | E::SetVibratoParam { .. }
        | E::SetGlideUnisonParam { .. }
        | E::SetFxBusParam { .. }
        | E::SetGlobalFxParam { .. }
        | E::MomentaryFxUpdate(_) => (QueueKind::Latest, QueueEventClass::StructuralNonRetiring),
        E::PreviewSample { .. } => (QueueKind::Preview, QueueEventClass::StructuralRetiring),
        E::SetPreparedInstruments { .. }
        | E::SetPreparedAudioConfig { .. }
        | E::SetPreparedInstrumentOwner { .. }
        | E::SetPreparedSampleBank { .. }
        | E::SetPreparedFxBusSlot { .. }
        | E::SetPreparedGlobalFxSlot { .. }
        | E::PreparedMomentaryFxStart { .. }
        | E::MomentaryFxStop { .. } => (QueueKind::Structural, QueueEventClass::StructuralRetiring),
        E::ProbeMark { .. } => (QueueKind::Structural, QueueEventClass::StructuralBarrier),
    }
}
