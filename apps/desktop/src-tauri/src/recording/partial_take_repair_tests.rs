use crate::recording::DesktopRecording;
use crate::test_hang_guard::TEST_HANG_GUARD;
use media_recording::repair_partial_takes;
use std::fs;
use std::time::{Duration, Instant};

#[test]
fn a_partial_audio_video_take_is_saved_as_incomplete() {
    let root = std::env::temp_dir().join(format!(
        "octessera-desktop-avi-repair-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&root);
    let screen = root.join("screen-recordings");
    let recording = DesktopRecording::with_screen_directory(root.join("audio"), screen.clone());
    recording.start_audio_oled(1).unwrap();
    let crashed = root.join("crashed");
    fs::create_dir_all(&crashed).unwrap();
    let active = media_recording::partial_take_paths(&screen);
    assert_eq!(active.len(), 1);
    let deadline = Instant::now() + TEST_HANG_GUARD;
    while !fs::read(&active[0]).is_ok_and(|bytes| bytes.windows(4).any(|w| w == b"movi")) {
        assert!(
            Instant::now() < deadline,
            "the recorder never wrote its header"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    fs::copy(&active[0], crashed.join("interrupted.partial.avi")).unwrap();
    recording.stop_audio().unwrap();

    repair_partial_takes(media_recording::partial_take_paths(&crashed));

    let names = fs::read_dir(&crashed)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect::<Vec<_>>();
    assert_eq!(names, ["interrupted.incomplete.avi"]);
    let _ = fs::remove_dir_all(root);
}

#[test]
fn a_take_another_recorder_still_writes_is_left_alone() {
    let root = std::env::temp_dir().join(format!(
        "octessera-desktop-avi-repair-live-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&root);
    let screen = root.join("screen-recordings");
    let recording = DesktopRecording::with_screen_directory(root.join("audio"), screen.clone());
    recording.start_audio_oled(1).unwrap();
    let live = media_recording::partial_take_paths(&screen);
    assert_eq!(live.len(), 1);

    repair_partial_takes(live.clone());

    assert!(live[0].is_file());
    assert_eq!(media_recording::partial_take_paths(&screen), live);
    recording.stop_audio().unwrap();
    let names = fs::read_dir(&screen)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect::<Vec<_>>();
    assert_eq!(names.len(), 1);
    assert!(!names[0].contains(".incomplete."), "{names:?}");
    assert!(!names[0].contains(".partial."), "{names:?}");
    let _ = fs::remove_dir_all(root);
}
