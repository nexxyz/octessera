use super::super::routing_tree::worker::{RoutingTreeOwnerData, RoutingTreeWorkerContext};
use super::super::source_worker_protocol::WorkStamp;

pub(in crate::synth::engine) struct OwnerEnvelope {
    pub(in crate::synth::engine) runtime_generation: u64,
    pub(in crate::synth::engine) parity: usize,
    pub(in crate::synth::engine) bus_carriers: [Option<
        super::super::bus_chain_owner::BusChainCarrier,
    >; super::super::super::types::BUS_COUNT],
    pub(in crate::synth::engine) routing_tree: Option<RoutingTreeOwnerData>,
}

pub(in crate::synth::engine) struct RoutingTreeWork {
    pub(super) owner: OwnerEnvelope,
    pub(super) stamp: WorkStamp,
    pub(super) context: RoutingTreeWorkerContext,
}

impl RoutingTreeWork {
    pub(super) fn render(&mut self) -> Result<(), ()> {
        super::super::routing_tree::worker::render_owner(&mut self.owner, self.context, self.stamp)
    }
}

pub(in crate::synth::engine) struct CompletedEnvelope {
    pub(super) owner: OwnerEnvelope,
    pub(super) stamp: WorkStamp,
    pub(super) render_ok: bool,
    pub(super) worker_exited: bool,
    pub(super) transport_failed: bool,
    pub(super) dsp_duration_ns: u64,
}

pub(in crate::synth::engine) struct WorkerExit {
    pub(super) unsent_completion: Option<CompletedEnvelope>,
}

impl CompletedEnvelope {
    pub(super) fn from_routing_tree_work(
        work: RoutingTreeWork,
        worker_exited: bool,
        render_ok: bool,
        dsp_duration_ns: u64,
    ) -> Self {
        Self {
            owner: work.owner,
            stamp: work.stamp,
            render_ok,
            worker_exited,
            transport_failed: false,
            dsp_duration_ns,
        }
    }
}
