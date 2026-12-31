use super::super::bus_chain_owner::BusChainCarrier;

pub(super) fn combine_bus_carriers(
    mut first: [Option<BusChainCarrier>; super::super::super::types::BUS_COUNT],
    mut second: [Option<BusChainCarrier>; super::super::super::types::BUS_COUNT],
) -> [Option<BusChainCarrier>; super::super::super::types::BUS_COUNT] {
    std::array::from_fn(|logical_bus_id| {
        first[logical_bus_id]
            .take()
            .or_else(|| second[logical_bus_id].take())
    })
}
