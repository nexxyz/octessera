use playback_runtime::{
    encode_user_data_bundle, new_user_data_bundle, pi_default_config, preference_delta_from_config,
    split_system_patch_documents, UserDataBundleMetadata, UserDataMusicalState, UserDataPreset,
};
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicIsize, Ordering};

struct CountingAllocator;

static LIVE: AtomicIsize = AtomicIsize::new(0);
static PEAK: AtomicIsize = AtomicIsize::new(0);

unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let size = layout.size() as isize;
        let live = LIVE.fetch_add(size, Ordering::Relaxed) + size;
        PEAK.fetch_max(live, Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        LIVE.fetch_sub(layout.size() as isize, Ordering::Relaxed);
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let delta = new_size as isize - layout.size() as isize;
        let live = LIVE.fetch_add(delta, Ordering::Relaxed) + delta;
        PEAK.fetch_max(live, Ordering::Relaxed);
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

const PRESETS: usize = 55;

#[test]
fn export_bundle_peak_stays_small() {
    let canonical = pi_default_config();
    let patch = split_system_patch_documents(&canonical).unwrap().patch;
    let presets = (0..PRESETS)
        .map(|index| UserDataPreset {
            display_name: format!("Preset {index:02}"),
            patch: patch.clone(),
        })
        .collect::<Vec<_>>();
    let preferences = preference_delta_from_config(&canonical, &canonical).unwrap();
    let live = LIVE.load(Ordering::Relaxed);
    PEAK.store(live, Ordering::Relaxed);

    let bundle = new_user_data_bundle(
        UserDataBundleMetadata {
            board_profile: "test".into(),
            runtime_version: "0".into(),
        },
        presets,
        UserDataMusicalState {
            patch: patch.clone(),
        },
        UserDataMusicalState {
            patch: patch.clone(),
        },
        preferences,
        false,
        Vec::new(),
        &canonical,
    )
    .unwrap();
    let build_peak = PEAK.load(Ordering::Relaxed) - live;
    let held = LIVE.load(Ordering::Relaxed);
    PEAK.store(held, Ordering::Relaxed);
    let bytes = encode_user_data_bundle(&bundle).unwrap();
    let encode_peak = PEAK.load(Ordering::Relaxed) - held;
    println!(
        "[MEM] archive {} bytes; build peak {} bytes; encode peak {} bytes; bundle held {} bytes",
        bytes.len(),
        build_peak,
        encode_peak,
        held - live
    );
    let reference = serde_json::to_vec(&serde_json::to_value(&bundle).unwrap()).unwrap();
    assert!(
        bytes == reference,
        "encoded bytes differ from the key-sorted tree encoding"
    );
    assert!(build_peak < BUILD_LIMIT, "build peaked {build_peak} bytes");
    assert!(
        encode_peak < ENCODE_LIMIT,
        "encode peaked {encode_peak} bytes"
    );
}

const BUILD_LIMIT: isize = 20 << 20;
const ENCODE_LIMIT: isize = 16 << 20;
