use super::*;

#[test]
fn saved_copies_list_and_load_by_id_checked_against_system() {
    let dir = crate::test_temp_dir::unique_temp_path("octessera-pi-saved-copies");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let documents = playback_runtime::split_system_patch_documents(
        &crate::user_data_archive::canonical_defaults(),
    )
    .unwrap();
    save_json(&dir.join("system.json"), &documents.system).unwrap();
    let service = PiPlatformService::new(dir.clone(), dir.join("samples"));
    assert!(service.list_saved_copies_now().unwrap().is_empty());
    save_json(&recovery_patch_path(&dir), &documents.patch).unwrap();
    save_json(&dir.join("backups").join("bak-5.json"), &documents.patch).unwrap();
    save_json(
        &dir.join("backups").join("bak-3.json"),
        &serde_json::json!({ "kind": "x" }),
    )
    .unwrap();

    let ids: Vec<String> = service
        .list_saved_copies_now()
        .unwrap()
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    assert_eq!(ids, ["recovery", "bak-5", "bak-3"]);
    assert_eq!(
        service.load_saved_copy_now("recovery").unwrap(),
        Some(documents.patch.clone())
    );
    save_json(&dir.join("backups").join("bak-9.json"), &documents.patch).unwrap();
    assert_eq!(
        service.load_saved_copy_now("bak-5").unwrap(),
        Some(documents.patch)
    );
    assert!(service.load_saved_copy_now("bak-3").is_err());
    assert_eq!(service.load_saved_copy_now("bak-4").unwrap(), None);
    let _ = std::fs::remove_dir_all(dir);
}
