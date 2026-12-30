use super::*;
use crate::native_runner::modulation::target::classify_key;
use crate::native_runner::play_fx::config::play_fx_types;

/// How many keys under `prefix` a picker offers, and which of them cannot be assigned.
fn offered_under(runner: &mut NativeRunner, prefix: &str) -> (usize, Vec<String>) {
    runner.rebuild_menu();
    let mut offered = Vec::new();
    offered_bindings(&runner.menu.browsable_root(), &mut offered);
    offered.retain(|binding| binding.key.starts_with(prefix));
    let count = offered.len();
    let refused = offered
        .into_iter()
        .map(|binding| binding.key)
        .filter(|key| classify_key(key).is_none())
        .collect();
    (count, refused)
}

#[test]
fn every_play_fx_row_a_picker_offers_can_be_assigned() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    for fx_type in play_fx_types() {
        runner.menu.set_enum_value_for_key("play.fx.type", fx_type);
        runner.apply_or_schedule_menu_key("play.fx.type").unwrap();
        let (count, refused) = offered_under(&mut runner, "play.fx.");
        assert!(count > 0, "{fx_type} offers nothing");
        assert_eq!(refused, Vec::<String>::new(), "{fx_type}");
    }
}

#[test]
fn every_behavior_row_a_picker_offers_can_be_assigned() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let mut offered = 0;
    for behavior_id in platform_core::list_native_behavior_ids() {
        select_behavior(&mut runner, behavior_id);
        let (count, refused) =
            offered_under(&mut runner, &format!("layers.0.build.{behavior_id}."));
        assert_eq!(refused, Vec::<String>::new(), "{behavior_id}");
        offered += count;
    }
    assert!(offered > 100, "{offered}");
}

#[test]
fn every_bend_row_a_picker_offers_can_be_assigned_and_bend_range_is_not_offered() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let (slot_bends, refused) = offered_under(&mut runner, "instruments.");
    assert!(slot_bends > 0);
    assert_eq!(refused, Vec::<String>::new());
    let mut offered = Vec::new();
    offered_bindings(&runner.menu.browsable_root(), &mut offered);
    let distinct = |suffix: &str| {
        offered
            .iter()
            .filter(|binding| binding.key.ends_with(suffix))
            .map(|binding| binding.key.as_str())
            .collect::<std::collections::BTreeSet<_>>()
            .len()
    };
    assert_eq!(distinct(".bend"), 8, "one Bend row per instrument slot");
    assert_eq!(
        distinct(".bendRange"),
        0,
        "Bend Range is a setting, not a target"
    );
    let (lanes, refused) = offered_under(&mut runner, "layers.0.link.");
    assert_eq!(refused, Vec::<String>::new());
    for source in ModulationAxis::ALL {
        let lane = format!("layers.0.link.{}.bend.", source.wire_name());
        assert!(
            offered
                .iter()
                .filter(|binding| binding.key.starts_with(&lane))
                .count()
                >= 4,
            "{lane} rows are offered"
        );
    }
    assert!(lanes > 0);
}
