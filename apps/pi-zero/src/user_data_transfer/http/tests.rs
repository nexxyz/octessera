use super::*;
use crate::user_data_transfer::restore_tests::restore_service;

#[test]
fn media_export_collects_media_without_the_store_lock() {
    let (service, root) = restore_service("export-unlocked-media");
    let inner = service.inner.clone();
    let mut collected = false;
    let plan = user_export_plan(&inner, true, || {
        collected = true;
        assert!(inner.store_lock.try_lock().is_ok());
        Ok(Vec::new())
    })
    .unwrap();
    assert!(collected);
    assert!(plan.media.is_empty());
    let _ = fs::remove_dir_all(root);
}
