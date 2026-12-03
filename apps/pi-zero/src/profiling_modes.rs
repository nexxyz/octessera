//! Diagnostic run modes: the DSP profile, timing load ramp, Aux timing study and hardware noise
//! test exist only in the instrumented `profiling` build. Production builds refuse their flags
//! instead of starting up.

#[cfg(feature = "profiling")]
pub(crate) fn run_requested() {
    use crate::{dsp_profile, exit_code};
    if dsp_profile::profile_requested() {
        std::process::exit(exit_code(dsp_profile::run_dsp_profile().is_ok()));
    }
}

#[cfg(not(feature = "profiling"))]
pub(crate) fn run_requested() {
    let flagged = std::env::args().skip(1).any(|arg| arg == "--profile-dsp");
    let dsp_profile = cfg!(board_not_orange)
        && std::env::var("OCTESSERA_PI_PROFILE_DSP").is_ok_and(|value| {
            matches!(
                value.trim().to_ascii_lowercase().as_str(),
                "1" | "true" | "profile" | "dsp"
            )
        });
    let timing_load = [
        "OCTESSERA_TIMING_LOAD",
        "OCTESSERA_TIMING_AUTOAUX",
        "OCTESSERA_TIMING_KEEP_AWAKE",
    ]
    .iter()
    .any(|name| std::env::var_os(name).is_some());
    if flagged || dsp_profile || timing_load {
        eprintln!("profiling modes need the profiling build (cargo feature `profiling`)");
        std::process::exit(2);
    }
}
