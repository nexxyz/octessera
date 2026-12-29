//! A Custom Arp's pattern: eight steps, each one degree up from the lowest key down, counted in
//! semitones, in the layer's scale and key, or in the layer's scale built on that key, as it is
//! or an octave up, a semitone down, or both, or a rest; played Forward, Backward or Ping-Pong
//! over its first Length steps.

use super::config_dto::PatternStepDto;
use super::link_arp_order::{order_of, PatternNote};
use super::{NativeLinkLayer, NativeRunner};
use serde_json::{json, Value};

pub(crate) const PATTERN_STEPS: usize = 8;

platform_core::wire_name_enum! {
    /// The order a Custom Arp plays its steps in; Ping-Pong turns at each end without playing it
    /// twice.
    #[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
    pub(crate) enum ArpDirection {
        #[default]
        Forward => "forward",
        Backward => "backward",
        PingPong => "ping_pong",
    }
}

platform_core::wire_name_enum! {
    /// What a step's degree counts in up from the lowest key down: every semitone, the layer's
    /// scale in the layer's key (a key off the scale starting from the next scale note up), or
    /// the layer's scale built on that key.
    #[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
    pub(crate) enum ArpDegrees {
        Chromatic => "chromatic",
        #[default]
        LayerKey => "layer_key",
        NoteKey => "note_key",
    }
}

impl ArpDegrees {
    /// The pitch classes the degrees walk from the held note `held` on `link`, one bit each.
    fn classes(self, held: u8, link: &NativeLinkLayer) -> u16 {
        let root = match self {
            Self::Chromatic => return 0xFFF,
            Self::LayerKey => platform_core::NOTE_SET_ROOTS
                .iter()
                .position(|root| *root == link.root)
                .expect("a validated root"),
            Self::NoteKey => usize::from(held % 12),
        };
        platform_core::note_set_by_id(&link.scale)
            .expect("a validated note set")
            .intervals
            .iter()
            .fold(0, |classes, interval| {
                classes | 1 << ((root + usize::from(*interval)) % 12)
            })
    }
}

platform_core::wire_name_enum! {
    /// How a step plays its degree: as it is, an octave up, a semitone down, or a semitone down
    /// an octave up; a tap on its tile steps through them in this order.
    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    pub(crate) enum StepVariant {
        Note => "note",
        Octave => "octave",
        Flat => "flat",
        FlatOctave => "flat_octave",
    }
}

impl StepVariant {
    fn semitones(self) -> i8 {
        match self {
            Self::Note => 0,
            Self::Octave => 12,
            Self::Flat => -1,
            Self::FlatOctave => 11,
        }
    }

    /// The variant a tap brings next; None after the last, the step a rest.
    fn next(self) -> Option<Self> {
        match self {
            Self::Note => Some(Self::Octave),
            Self::Octave => Some(Self::Flat),
            Self::Flat => Some(Self::FlatOctave),
            Self::FlatOctave => None,
        }
    }
}

/// One step's note: scale degree 1..=8 (1 the root) and how it plays it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct PatternStep {
    pub(crate) degree: u8,
    pub(crate) variant: StepVariant,
}

impl PatternStep {
    /// How far from the held note `held` it plays: up to its degree's note of `classes`, the
    /// first at or above the held note being degree 1, then its variant's shift.
    pub(super) fn semitones(self, held: u8, classes: u16) -> i8 {
        let mut offset = 0_u8;
        let mut degree = 0;
        loop {
            if classes >> ((u16::from(held) + u16::from(offset)) % 12) & 1 == 1 {
                degree += 1;
                if degree >= self.degree {
                    break;
                }
            }
            offset += 1;
        }
        offset as i8 + self.variant.semitones()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct ArpPattern {
    pub(crate) steps: [Option<PatternStep>; PATTERN_STEPS],
    pub(crate) degrees: ArpDegrees,
    pub(crate) direction: ArpDirection,
    pub(crate) length: u8,
}

/// A rising run up the scale, degree 1 to 8, so Custom plays something from the start.
impl Default for ArpPattern {
    fn default() -> Self {
        Self {
            steps: std::array::from_fn(|step| {
                Some(PatternStep {
                    degree: step as u8 + 1,
                    variant: StepVariant::Note,
                })
            }),
            degrees: ArpDegrees::LayerKey,
            direction: ArpDirection::Forward,
            length: PATTERN_STEPS as u8,
        }
    }
}

impl ArpPattern {
    fn len(&self) -> usize {
        usize::from(self.length.clamp(1, PATTERN_STEPS as u8))
    }

    /// How many turns one pass takes.
    pub(super) fn turns(&self) -> usize {
        match self.direction {
            ArpDirection::PingPong => (2 * self.len()).saturating_sub(2).max(1),
            _ => self.len(),
        }
    }

    /// The step turn `place` of a pass plays.
    pub(super) fn step_at(&self, place: usize) -> usize {
        let last = self.len() - 1;
        let place = place % self.turns();
        match self.direction {
            ArpDirection::Forward => place,
            ArpDirection::Backward => last - place,
            ArpDirection::PingPong => place.min(2 * last - place),
        }
    }

    /// What a tap on `step`'s tile of `degree` makes it: on its own degree its next variant,
    /// after the last a rest; on another degree that degree as it is.
    pub(super) fn tapped(&self, step: usize, degree: u8) -> Option<PatternStep> {
        match self.steps.get(step).copied().flatten() {
            Some(current) if current.degree == degree => current
                .variant
                .next()
                .map(|variant| PatternStep { degree, variant }),
            _ => Some(PatternStep {
                degree,
                variant: StepVariant::Note,
            }),
        }
    }

    pub(super) fn steps_payload(&self) -> Value {
        Value::Array(
            self.steps
                .iter()
                .map(|step| {
                    step.map_or(Value::Null, |step| {
                        json!({ "degree": step.degree, "variant": step.variant.wire_name() })
                    })
                })
                .collect(),
        )
    }

    pub(super) fn apply_steps_payload(&mut self, saved: &[Option<PatternStepDto>]) {
        for (step, saved) in self.steps.iter_mut().zip(saved) {
            *step = saved.as_ref().and_then(|saved| {
                Some(PatternStep {
                    degree: saved.degree.clamp(1, PATTERN_STEPS as i64) as u8,
                    variant: StepVariant::from_wire_name(&saved.variant)?,
                })
            });
        }
    }
}

impl NativeRunner {
    /// What the layer's Custom pool for `slot` plays this turn, its pass going on to the next
    /// step: the step's degree up from the pool's lowest key in the layer's scale and key as they
    /// are now, or nothing on a rest.
    pub(super) fn custom_arp_turn(
        &mut self,
        layer_index: usize,
        slot: usize,
        pattern: &ArpPattern,
    ) -> Option<PatternNote> {
        let link = &self.layers[layer_index].link;
        let pool = &mut self.link_arp.pools[layer_index][slot];
        if pool.place >= pattern.turns() {
            pool.place = 0;
        }
        let step = pattern.step_at(pool.place);
        pool.place += 1;
        pool.last = None;
        pool.played = None;
        pool.step = Some(step);
        let played = pattern.steps[step]?;
        let (key, lowest) = pool
            .keys
            .iter()
            .enumerate()
            .min_by_key(|(_, key)| order_of(&key.press))?;
        let held = lowest.press.key.note;
        let classes = pattern.degrees.classes(held, link);
        Some(PatternNote {
            key,
            shift: played.semitones(held, classes),
        })
    }
}
