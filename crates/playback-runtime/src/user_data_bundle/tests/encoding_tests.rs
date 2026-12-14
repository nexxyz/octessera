use super::*;

#[test]
fn encoded_bytes_equal_the_key_sorted_tree_encoding() {
    let mut preferences = UserPreferenceDelta::empty();
    preferences
        .values
        .insert("bluetooth".into(), json!({ "enabled": true }));
    preferences
        .values
        .insert("displayBrightness".into(), json!(6));
    let media = media_reference_from_bytes(
        UserDataMediaKind::Sample,
        "kit-kick".into(),
        "Kick.wav".into(),
        b"sample bytes",
    )
    .unwrap();
    let result = new_user_data_bundle(
        UserDataBundleMetadata {
            board_profile: "raspberry-pi-zero-2w".into(),
            runtime_version: "0.9.6".into(),
        },
        vec![UserDataPreset {
            display_name: "Zed".into(),
            patch: patch(),
        }],
        UserDataMusicalState { patch: patch() },
        UserDataMusicalState { patch: patch() },
        preferences,
        true,
        vec![media],
        &canonical_defaults(),
    )
    .unwrap();
    let tree = serde_json::to_vec(&serde_json::to_value(&result).unwrap()).unwrap();
    assert_eq!(encode_user_data_bundle(&result).unwrap(), tree);
}
