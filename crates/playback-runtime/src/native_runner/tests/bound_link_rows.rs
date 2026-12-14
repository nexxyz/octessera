use super::*;

fn bind(runner: &mut NativeRunner, key: &str, value: Value) {
    assert!(runner.apply_param_binding_value(key, value, &mut BTreeMap::new()));
}

#[test]
fn a_binding_that_flips_scan_mode_or_a_lane_shows_and_hides_its_rows() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let has = |runner: &NativeRunner, key: &str| runner.menu.item_for_key(key).is_some();
    let (axis, from) = ("layers.0.link.scanAxis", "layers.0.link.x.velocity.from");
    assert!(!has(&runner, axis));
    assert!(!has(&runner, from));

    bind(&mut runner, "layers.0.link.scanMode", json!("scanning"));
    bind(&mut runner, "layers.0.link.x.velocity.enabled", json!(true));
    assert!(has(&runner, axis));
    assert!(has(&runner, from));

    bind(&mut runner, "layers.0.link.scanMode", json!("none"));
    bind(
        &mut runner,
        "layers.0.link.x.velocity.enabled",
        json!(false),
    );
    assert!(!has(&runner, axis));
    assert!(!has(&runner, from));
}
