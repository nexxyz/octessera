#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum UtilityMode {
    Normal,
    InteractiveNoise,
}

pub(crate) fn from_process() -> UtilityMode {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let hardware_noise_test = std::env::var("OCTESSERA_PI_HARDWARE_NOISE_TEST").ok();
    parse(&args, hardware_noise_test.as_deref())
}

fn parse(args: &[String], hardware_noise_test: Option<&str>) -> UtilityMode {
    if args.iter().any(|arg| arg == "--hardware-noise-test") || truthy(hardware_noise_test) {
        UtilityMode::InteractiveNoise
    } else {
        UtilityMode::Normal
    }
}

/// The first argument the normal runtime does not take: it takes only `--profile-ui`, so a
/// mistyped flag such as `--hardware-test` refuses to start instead of starting the instrument.
pub(crate) fn unexpected_normal_argument() -> Option<String> {
    unexpected_argument(&std::env::args().skip(1).collect::<Vec<_>>()).cloned()
}

fn unexpected_argument(args: &[String]) -> Option<&String> {
    args.iter().find(|arg| *arg != "--profile-ui")
}

fn truthy(value: Option<&str>) -> bool {
    value.is_some_and(|value| matches!(value.trim().to_ascii_lowercase().as_str(), "1" | "true"))
}

#[cfg(test)]
mod tests {
    use super::{parse, unexpected_argument, UtilityMode};

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).into()).collect()
    }

    #[test]
    fn normal_mode_is_selected_without_utility_flags() {
        assert_eq!(parse(&[], None), UtilityMode::Normal);
        assert_eq!(
            parse(&args(&["--print-build-metadata"]), None),
            UtilityMode::Normal
        );
    }

    #[test]
    fn the_noise_test_is_selected_by_its_flag_or_environment_variable() {
        assert_eq!(
            parse(&args(&["--hardware-noise-test"]), None),
            UtilityMode::InteractiveNoise
        );
        assert_eq!(parse(&[], Some("1")), UtilityMode::InteractiveNoise);
    }

    #[test]
    fn the_normal_runtime_takes_only_the_ui_profile_flag() {
        assert_eq!(unexpected_argument(&[]), None);
        assert_eq!(unexpected_argument(&args(&["--profile-ui"])), None);
        assert_eq!(
            unexpected_argument(&args(&["--profile-ui", "--hardware-test"])),
            Some(&"--hardware-test".to_string())
        );
    }
}
