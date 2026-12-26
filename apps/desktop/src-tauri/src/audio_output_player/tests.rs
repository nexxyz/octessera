use super::OutputPlayer;
use crate::audio_output_watch::OutputCheck;
use std::cell::RefCell;

/// Counts the outputs pulling the engine, which must never be two.
#[derive(Default)]
struct Devices {
    missing: RefCell<Vec<&'static str>>,
    sounding: RefCell<Vec<String>>,
}

struct FakeOutput<'a>(&'a Devices);

impl Drop for FakeOutput<'_> {
    fn drop(&mut self) {
        self.0.sounding.borrow_mut().pop();
    }
}

impl Devices {
    fn open<'a>(
        &'a self,
    ) -> impl FnMut(Option<&str>) -> Result<Box<dyn FnOnce() -> FakeOutput<'a> + 'a>, String> {
        move |device| {
            let name = device.unwrap_or("default").to_owned();
            if self.missing.borrow().contains(&name.as_str()) {
                return Err(format!("{name} is missing"));
            }
            Ok(Box::new(move || {
                let mut sounding = self.sounding.borrow_mut();
                assert!(sounding.is_empty(), "{name} on top of {sounding:?}");
                sounding.push(name);
                FakeOutput(self)
            }))
        }
    }

    fn sounding(&self) -> Vec<String> {
        self.sounding.borrow().clone()
    }
}

fn never(_: Option<&str>) -> Result<fn() -> FakeOutput<'static>, String> {
    panic!("a healthy output is not reopened")
}

#[test]
fn a_pick_moves_the_sound_and_never_doubles_it() {
    let devices = Devices::default();
    let mut player = OutputPlayer::new(None);
    player.play_picked(devices.open()).unwrap();
    assert_eq!(devices.sounding(), ["default"]);

    for device in [Some("usb"), Some("hdmi"), None] {
        let picked = player.pick(device.map(str::to_owned), devices.open());
        assert_eq!(picked, Ok(false));
        assert_eq!(devices.sounding(), [device.unwrap_or("default")]);
        assert_eq!((player.picked(), player.playing()), (device, device));
    }
}

#[test]
fn a_pick_that_does_not_open_keeps_the_old_output_and_pick() {
    let devices = Devices::default();
    let mut player = OutputPlayer::new(Some("usb".into()));
    player.play_picked(devices.open()).unwrap();
    devices.missing.borrow_mut().push("hdmi");

    assert!(player.pick(Some("hdmi".into()), devices.open()).is_err());
    assert_eq!(devices.sounding(), ["usb"]);
    assert_eq!(
        (player.picked(), player.playing()),
        (Some("usb"), Some("usb"))
    );
}

#[test]
fn a_missing_pick_plays_through_the_default_until_play_finds_it_again() {
    let devices = Devices::default();
    devices.missing.borrow_mut().push("usb");
    let mut player = OutputPlayer::new(Some("usb".into()));
    player.play_picked(devices.open()).unwrap();
    assert_eq!(devices.sounding(), ["default"]);
    assert_eq!((player.picked(), player.playing()), (Some("usb"), None));

    assert_eq!(player.play_picked(devices.open()), Ok(false));
    assert_eq!(devices.sounding(), ["default"]);

    devices.missing.borrow_mut().clear();
    player.play_picked(devices.open()).unwrap();
    assert_eq!(devices.sounding(), ["usb"]);
}

#[test]
fn a_lost_default_output_is_reopened_only_on_request() {
    let devices = Devices::default();
    let mut player = OutputPlayer::new(None);
    player.play_picked(devices.open()).unwrap();
    assert_eq!(player.check(40), OutputCheck::Unchanged);
    assert_eq!(player.check(40), OutputCheck::Stalled);

    devices.missing.borrow_mut().push("default");
    assert!(player.play_picked(devices.open()).is_err());
    assert!(devices.sounding().is_empty());
    assert_eq!(player.check(40), OutputCheck::Unchanged);

    devices.missing.borrow_mut().clear();
    assert_eq!(player.play_picked(devices.open()), Ok(true));
    assert_eq!(devices.sounding(), ["default"]);
}

#[test]
fn a_healthy_output_is_left_alone() {
    let devices: &'static Devices = Box::leak(Box::default());
    let mut player = OutputPlayer::new(None);
    player.play_picked(devices.open()).unwrap();
    assert_eq!(player.play_picked(never), Ok(false));
    player.pick(Some("usb".into()), devices.open()).unwrap();
    assert_eq!(player.pick(Some("usb".into()), never), Ok(false));
}

/// The computer's default can be another output than when the app opened it.
#[test]
fn a_click_on_system_default_opens_the_default_again() {
    let devices = Devices::default();
    let mut player = OutputPlayer::new(None);
    player.play_picked(devices.open()).unwrap();
    let mut opened = Vec::new();
    let mut open = devices.open();
    let picked = player.pick(None, |device| {
        opened.push(device.map(str::to_owned));
        open(device)
    });
    assert_eq!(picked, Ok(false));
    assert_eq!(opened, [None]);
    assert_eq!(devices.sounding(), ["default"]);
}

#[test]
fn nothing_counts_as_playing_once_the_pick_and_the_default_are_lost() {
    let devices = Devices::default();
    let mut player = OutputPlayer::new(Some("usb".into()));
    player.play_picked(devices.open()).unwrap();
    player.check(1);
    assert_eq!(player.check(1), OutputCheck::Stalled);
    devices.missing.borrow_mut().push("default");
    assert!(player.switch_to(None, devices.open()).is_err());
    assert_eq!((player.picked(), player.playing()), (Some("usb"), None));
    assert!(devices.sounding().is_empty());
}
