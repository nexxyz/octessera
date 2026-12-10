use super::*;

#[test]
fn sampler_picker_offers_its_level_filter_and_envelope_rows() {
    let mut sampler_config_instruments = [instrument(InstrumentType::Sampler)];
    sampler_config_instruments[0].sample_velocity_levels_enabled = true;
    let mut sampler_config = config();
    sampler_config.instruments = &sampler_config_instruments;
    let menu = NativeMenuModel::new(sampler_config);
    let picker = menu.item_for_key("aux:0:turn").expect("Aux binding picker");
    for field in [
        "tuneSemis",
        "amp.gainPct",
        "amp.velocitySensitivityPct",
        "baseVelocity",
        "filter.type",
        "filter.cutoffHz",
        "filter.resonance",
        "filter.envAmountPct",
        "filter.keyTrackingPct",
        "ampEnv.attackMs",
        "ampEnv.decayMs",
        "ampEnv.sustainPct",
        "ampEnv.releaseMs",
        "filterEnv.attackMs",
        "filterEnv.decayMs",
        "filterEnv.sustainPct",
        "filterEnv.releaseMs",
        "velocityLevels.high",
        "velocityLevels.medium",
        "velocityLevels.low",
    ] {
        let key = format!("aux:0:turn.instruments.0.sample.{field}");
        assert!(find_item_by_key(&picker, &key).is_some(), "{key}");
    }

    let fm_config_instruments = [instrument(InstrumentType::Fm)];
    let mut fm_config = config();
    fm_config.instruments = &fm_config_instruments;
    let fm_menu = NativeMenuModel::new(fm_config);
    let fm_picker = fm_menu
        .item_for_key("aux:0:turn")
        .expect("FM binding picker");
    for field in [
        "ratio",
        "index",
        "amp.gainPct",
        "filter.cutoffHz",
        "filter.resonance",
    ] {
        let key = format!("aux:0:turn.instruments.0.fm.{field}");
        assert!(find_item_by_key(&fm_picker, &key).is_some(), "{key}");
    }
    let key = "aux:0:turn.instruments.0.fm.filter.type";
    assert!(find_item_by_key(&fm_picker, key).is_some(), "{key}");
}
