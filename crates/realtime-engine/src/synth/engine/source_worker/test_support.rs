use super::lifecycle::OwnerEnvelope;
use super::*;

pub(crate) type SourceWorkerOwnerIdentity = (usize, usize, usize, Option<usize>);

impl SourceWorkerRuntime {
    pub(crate) fn home_owner_identities_for_test(&self) -> [SourceWorkerOwnerIdentity; 2] {
        std::array::from_fn(|parity| {
            let owner = self.take_home_owner_for_test(parity).expect("worker home");
            let identity = owner_identity(&owner);
            self.return_home_owner_for_test(owner);
            identity
        })
    }

    pub(in crate::synth::engine) fn take_home_owners_for_test(&self) -> Option<[OwnerEnvelope; 2]> {
        let first = self.take_home_owner_for_test(0)?;
        let Some(second) = self.take_home_owner_for_test(1) else {
            self.return_home_owner_for_test(first);
            return None;
        };
        Some([first, second])
    }

    pub(in crate::synth::engine) fn return_home_owners_for_test(&self, owners: [OwnerEnvelope; 2]) {
        for owner in owners {
            self.return_home_owner_for_test(owner);
        }
    }

    pub(crate) fn home_bus_carrier_assignments_for_test(
        &self,
    ) -> [[Option<Option<usize>>; super::super::super::types::BUS_COUNT]; SOURCE_WORKER_COUNT] {
        std::array::from_fn(|parity| {
            let owner = self.take_home_owner_for_test(parity).expect("worker home");
            let assignments = owner.bus_carriers.each_ref().map(|carrier| {
                carrier.as_ref().map(|carrier| {
                    carrier
                        .owner
                        .as_ref()
                        .and_then(|owner| owner.assigned_worker)
                })
            });
            self.return_home_owner_for_test(owner);
            assignments
        })
    }

    pub(crate) fn set_home_bus_assignment_for_test(&self, bus: usize, worker: usize) {
        let mut owners = self.take_home_owners_for_test().expect("worker homes");
        for owner in &mut owners {
            if let Some(chain) = owner.bus_carriers[bus]
                .as_mut()
                .and_then(|carrier| carrier.owner.as_mut())
            {
                chain.assigned_worker = Some(worker);
            }
        }
        self.return_home_owners_for_test(owners);
    }

    pub(super) fn take_home_owner_for_test(&self, parity: usize) -> Option<OwnerEnvelope> {
        self.home_rxs[parity].try_recv().ok()
    }

    pub(super) fn return_home_owner_for_test(&self, owner: OwnerEnvelope) {
        let parity = owner.parity;
        self.home_txs[parity].try_send(owner).expect("home mailbox");
    }
}

/// The owner's parity, its routing bank's synth and sample lanes, and the first sample buffer
/// those lanes hold, so a test can tell whether the same owner came back.
fn owner_identity(owner: &OwnerEnvelope) -> SourceWorkerOwnerIdentity {
    let bank = owner
        .routing_tree
        .as_ref()
        .and_then(|routing| routing.source_bank.as_deref());
    (
        owner.parity,
        bank.map_or(0, |bank| (&*bank.synth) as *const _ as usize),
        bank.map_or(0, |bank| (&*bank.sample) as *const _ as usize),
        bank.and_then(|bank| {
            bank.sample.iter().find_map(|voice| {
                voice
                    .buffer
                    .as_ref()
                    .map(|buffer| std::sync::Arc::as_ptr(&buffer.samples) as *const f32 as usize)
            })
        }),
    )
}
