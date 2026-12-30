use super::*;

/// Every press of the page that finds a layer says what it did, a transpose already set too.
#[test]
fn a_transpose_press_says_what_it_did() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Transpose);
    let tap = |runner: &mut NativeRunner, x, y| {
        runner.display.toast = None;
        grid_tap(runner, x, y);
        let toast = runner.display.toast.as_ref();
        toast.map(|toast| toast.message.clone())
    };
    assert_eq!(tap(&mut runner, 5, 3).as_deref(), Some("Transpose +7"));
    assert_eq!(tap(&mut runner, 5, 3).as_deref(), Some("Transpose +7"));
    assert_eq!(tap(&mut runner, 0, 0).as_deref(), Some("L1 transpose off"));
    assert_eq!(tap(&mut runner, 0, 0).as_deref(), Some("L1 transpose on"));
    runner.transpose.enabled.fill(false);
    assert_eq!(tap(&mut runner, 5, 3), None, "no layer is on");
}
