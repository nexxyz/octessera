use std::process::Command;

fn clean_command() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_octessera-pi"));
    command
        .env_remove("OCTESSERA_PI_HARDWARE_NOISE_TEST")
        .env_remove("OCTESSERA_PI_PROFILE_DSP");
    command
}

#[cfg(board_not_orange)]
#[test]
fn normal_metadata_mode_does_not_enter_hardware_runtime() {
    let output = clean_command()
        .arg("--print-build-metadata")
        .output()
        .expect("metadata command should start");

    assert_eq!(output.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&output.stdout).contains("board_profile"));
}

#[cfg(not(feature = "profiling"))]
#[test]
fn production_builds_refuse_profiling_modes() {
    let output = clean_command()
        .arg("--profile-dsp")
        .output()
        .expect("profiling request should start");

    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("build"));
}

#[cfg(all(board_orange, feature = "profiling"))]
#[test]
fn orange_normal_profile_utility_does_not_select_diagnostics() {
    let output = clean_command()
        .arg("--profile-dsp")
        .output()
        .expect("profile utility should start");

    assert_eq!(output.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&output.stdout).contains("board_profile,orange-pi-zero-2w"));
}

#[cfg(board_orange)]
#[test]
fn orange_build_rejects_the_hardware_noise_test() {
    let output = Command::new(env!("CARGO_BIN_EXE_octessera-pi"))
        .arg("--hardware-noise-test")
        .output()
        .expect("hardware-noise-test command should start");

    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr)
        .contains("only available on the canonical Raspberry build"));
}
