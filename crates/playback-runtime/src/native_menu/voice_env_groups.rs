use super::voice_config_read::config_number;
use super::{group, number_item, NativeMenuItem};
use crate::native_menu::{ENV_ATTACK_MS, ENV_DECAY_MS, ENV_RELEASE_MS, ENV_SUSTAIN_PCT};

pub(super) fn synth_env_group(
    label: &str,
    prefix: &str,
    env_key: &str,
    synth_config: &serde_json::Value,
) -> NativeMenuItem {
    group(
        label,
        vec![
            number_item(
                "Attack",
                format!("{prefix}.synth.{env_key}.attackMs"),
                config_number(synth_config, &[env_key, "attackMs"], 5),
                ENV_ATTACK_MS.0,
                ENV_ATTACK_MS.1,
                5,
            ),
            number_item(
                "Decay",
                format!("{prefix}.synth.{env_key}.decayMs"),
                config_number(synth_config, &[env_key, "decayMs"], 120),
                ENV_DECAY_MS.0,
                ENV_DECAY_MS.1,
                5,
            ),
            number_item(
                "Sustain",
                format!("{prefix}.synth.{env_key}.sustainPct"),
                config_number(synth_config, &[env_key, "sustainPct"], 70),
                ENV_SUSTAIN_PCT.0,
                ENV_SUSTAIN_PCT.1,
                1,
            ),
            number_item(
                "Release",
                format!("{prefix}.synth.{env_key}.releaseMs"),
                config_number(synth_config, &[env_key, "releaseMs"], 180),
                ENV_RELEASE_MS.0,
                ENV_RELEASE_MS.1,
                5,
            ),
        ],
    )
}

pub(super) fn sample_env_group(
    label: &str,
    prefix: &str,
    env_key: &str,
    config: &serde_json::Value,
) -> NativeMenuItem {
    group(
        label,
        vec![
            number_item(
                "Attack",
                format!("{prefix}.sample.{env_key}.attackMs"),
                config_number(config, &["attackMs"], 5),
                ENV_ATTACK_MS.0,
                ENV_ATTACK_MS.1,
                5,
            ),
            number_item(
                "Decay",
                format!("{prefix}.sample.{env_key}.decayMs"),
                config_number(config, &["decayMs"], 120),
                ENV_DECAY_MS.0,
                ENV_DECAY_MS.1,
                5,
            ),
            number_item(
                "Sustain",
                format!("{prefix}.sample.{env_key}.sustainPct"),
                config_number(config, &["sustainPct"], 70),
                ENV_SUSTAIN_PCT.0,
                ENV_SUSTAIN_PCT.1,
                1,
            ),
            number_item(
                "Release",
                format!("{prefix}.sample.{env_key}.releaseMs"),
                config_number(config, &["releaseMs"], 180),
                ENV_RELEASE_MS.0,
                ENV_RELEASE_MS.1,
                5,
            ),
        ],
    )
}
