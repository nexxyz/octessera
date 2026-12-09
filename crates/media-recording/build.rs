use platform_capabilities_build::{
    load_platform_capabilities, platform_capabilities_path, positive_usize,
};
use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    println!(
        "cargo:rerun-if-changed={}",
        platform_capabilities_path(&manifest_dir).display()
    );
    let value = load_platform_capabilities(&manifest_dir);
    let generated = format!(
        "pub const SAMPLE_RATE: u32 = {};\n",
        positive_usize(&value, "audioSampleRate")
    );
    let output_path =
        PathBuf::from(env::var("OUT_DIR").unwrap()).join("recording_sample_rate.generated.rs");
    fs::write(output_path, generated).unwrap();
}
