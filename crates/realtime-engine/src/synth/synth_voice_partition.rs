use super::pluck_string::{PluckRing, RING_LEN};
use super::runtime_state::Voice;
use super::types::SYNTH_VOICE_PARTITION_LANE_CAPACITY;
use super::voice_pool::{collect_render_lanes, VoicePartition};

pub(super) struct SynthVoicePartition {
    pub(super) parity: usize,
    pub(super) lanes: [Voice; SYNTH_VOICE_PARTITION_LANE_CAPACITY],
    pub(super) rings: [Option<Box<PluckRing>>; SYNTH_VOICE_PARTITION_LANE_CAPACITY],
    pub(super) render_lanes: [usize; SYNTH_VOICE_PARTITION_LANE_CAPACITY],
    pub(super) render_lane_count: usize,
}

impl SynthVoicePartition {
    pub(super) fn lane_and_ring_mut(
        &mut self,
        lane: usize,
    ) -> Option<(&mut Voice, &mut PluckRing)> {
        Some((
            self.lanes.get_mut(lane)?,
            self.rings.get_mut(lane)?.as_deref_mut()?,
        ))
    }
}

impl VoicePartition for SynthVoicePartition {
    type Voice = Voice;

    fn new(parity: usize) -> Self {
        Self {
            parity,
            lanes: [Voice::off(); SYNTH_VOICE_PARTITION_LANE_CAPACITY],
            rings: std::array::from_fn(|_| Some(Box::new([0.0; RING_LEN]))),
            render_lanes: [0; SYNTH_VOICE_PARTITION_LANE_CAPACITY],
            render_lane_count: 0,
        }
    }

    fn parity(&self) -> usize {
        self.parity
    }

    fn lanes(&self) -> &[Voice] {
        &self.lanes
    }

    fn lanes_mut(&mut self) -> &mut [Voice] {
        &mut self.lanes
    }

    fn rebuild_render_lanes(&mut self, lane_slots: &[Option<usize>]) {
        self.render_lane_count =
            collect_render_lanes(self.parity, lane_slots, &mut self.render_lanes);
    }

    /// The rings stay in the routing bank, so the home partition has none.
    #[cfg(feature = "routing-tree-executor")]
    fn routing_home(parity: usize) -> Self {
        Self {
            parity,
            lanes: [Voice::off(); SYNTH_VOICE_PARTITION_LANE_CAPACITY],
            rings: std::array::from_fn(|_| None),
            render_lanes: [0; SYNTH_VOICE_PARTITION_LANE_CAPACITY],
            render_lane_count: 0,
        }
    }

    #[cfg(feature = "routing-tree-executor")]
    fn clear_lanes(&mut self) {
        self.lanes.fill(Voice::off());
        self.render_lanes.fill(0);
        self.render_lane_count = 0;
    }
}
