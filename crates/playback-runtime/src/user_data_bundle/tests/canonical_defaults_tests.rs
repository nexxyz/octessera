use super::*;

#[test]
fn shipped_default_patches_are_already_canonical() {
    let canonical = canonical_defaults();
    for (name, config) in [
        ("desktop", crate::desktop_default_config()),
        ("pi", crate::pi_default_config()),
    ] {
        let shipped = crate::split_system_patch_documents(&config).unwrap().patch;
        let patch = with_added_keys(&without_retired_keys(&shipped));
        let normalized =
            crate::native_runner::normalize_user_data_patch_payload(patch.clone(), &canonical)
                .unwrap();
        assert_eq!(normalized, patch, "{name} default patch");
    }
}
