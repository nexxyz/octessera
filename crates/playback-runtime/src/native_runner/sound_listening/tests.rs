use super::*;
use realtime_engine::synth::SignalSource;

const RATE: u32 = 48_000;
const NOBODY: [Option<(HeardForm, ListenTo)>; LAYER_COUNT] = [None; LAYER_COUNT];

fn listening() -> (SoundListening, &'static SignalTap) {
    let tap: &'static SignalTap = Box::leak(Box::new(SignalTap::new()));
    (SoundListening::new(tap), tap)
}

fn layer(index: usize, form: HeardForm, to: ListenTo) -> [Option<(HeardForm, ListenTo)>; 8] {
    let mut wants = NOBODY;
    wants[index] = Some((form, to));
    wants
}

fn sine(hz: f32, amplitude: f32) -> impl Iterator<Item = f32> {
    (0..2048).map(move |i| amplitude * (std::f32::consts::TAU * hz * i as f32 / RATE as f32).sin())
}

#[test]
fn every_choice_has_its_own_name_and_a_form_reads_one_it_does_not_offer_as_its_first() {
    let mut names = std::collections::BTreeSet::new();
    for form in [HeardForm::Volumes, HeardForm::Bands] {
        for choice in ListenTo::choices(form) {
            assert!(names.insert(choice.wire_name()));
            assert_eq!(ListenTo::from_wire(&choice.wire_name()), Some(choice));
            assert_eq!(choice.heard_as(form), choice);
        }
    }
    assert_eq!(names.len(), 2 + 1 + 8 + 4);
    assert_eq!(ListenTo::from_wire("I9"), None);
    assert_eq!(
        ListenTo::Bus(1).heard_as(HeardForm::Volumes),
        ListenTo::Instruments
    );
    assert_eq!(ListenTo::Buses.heard_as(HeardForm::Wave), ListenTo::Master);
}

#[test]
fn the_tap_carries_only_what_layers_listen_to_and_nothing_once_they_stop() {
    let (mut sound, tap) = listening();
    let mut wants = layer(0, HeardForm::Bands, ListenTo::Instrument(2));
    wants[5] = Some((HeardForm::Wave, ListenTo::Bus(1)));
    sound.listen(wants);
    let both = SignalSet::from(SignalSource::Instrument(2)).with(SignalSource::Bus(1));
    assert_eq!(tap.selected(), both);
    assert!(!tap.measures_peaks());
    sound.listen(layer(3, HeardForm::Volumes, ListenTo::Buses));
    assert!(tap.selected().is_empty() && tap.measures_peaks());
    sound.listen(NOBODY);
    assert!(!tap.measures_peaks());
    assert_eq!(sound.hear(3), None);
}

#[test]
fn volumes_keep_the_loudest_since_the_layers_own_last_step() {
    let (mut sound, tap) = listening();
    let mut wants = layer(0, HeardForm::Volumes, ListenTo::Instruments);
    wants[1] = wants[0];
    sound.listen(wants);
    tap.raise_peak(SignalSource::Instrument(0), 1.0);
    tap.raise_peak(SignalSource::Instrument(7), 0.0);
    sound.listen(wants);
    assert_eq!(sound.hear(0).unwrap(), [127, 0, 0, 0, 0, 0, 0, 0]);
    tap.raise_peak(SignalSource::Instrument(0), 0.1);
    sound.listen(wants);
    assert_eq!(sound.hear(1).unwrap()[0], 127, "still the hit before");
    assert!((78..=82).contains(&sound.hear(0).unwrap()[0]), "20 dB down");
}

#[test]
fn buses_stand_where_the_mix_page_puts_them_with_the_master_sixth() {
    let (mut sound, tap) = listening();
    let wants = layer(0, HeardForm::Volumes, ListenTo::Buses);
    sound.listen(wants);
    tap.raise_peak(SignalSource::Instrument(1), 1.0);
    tap.raise_peak(SignalSource::Bus(3), 1.0);
    tap.raise_peak(SignalSource::Master, 1.0);
    sound.listen(wants);
    assert_eq!(sound.hear(0).unwrap(), [0, 0, 0, 127, 0, 127, 0, 0]);
}

#[test]
fn a_tone_is_heard_in_its_band_and_a_wave_as_its_shape() {
    let (mut sound, tap) = listening();
    let source = SignalSource::Instrument(4);
    let mut wants = layer(0, HeardForm::Bands, ListenTo::Instrument(4));
    wants[2] = Some((HeardForm::Wave, ListenTo::Instrument(4)));
    tap.publish_mono(source, sine(5_000.0, 1.0), RATE);
    sound.listen(wants);
    assert_eq!(sound.hear(0), Some([0; 8]), "played before it listened");
    assert_eq!(sound.hear(2), Some([64; 8]));

    tap.publish_mono(source, sine(187.5, 0.5), RATE);
    sound.listen(wants);
    let bands = sound.hear(0).unwrap();
    assert_eq!((0..8).max_by_key(|band| bands[*band]), Some(2), "{bands:?}");
    assert!(bands[2] > 110 && bands[6] < 30, "{bands:?}");
    let wave = sound.hear(2).unwrap();
    assert!(wave[2] > 120 && wave[6] < 8, "one cycle: {wave:?}");
}

#[test]
fn what_was_heard_holds_a_moment_and_then_falls_silent() {
    let (mut sound, tap) = listening();
    let wants = layer(0, HeardForm::Bands, ListenTo::Master);
    sound.listen(wants);
    tap.publish_mono(SignalSource::Master, sine(1_000.0, 1.0), RATE);
    sound.listen(wants);
    let heard = sound.hear(0).unwrap();
    assert!(heard.iter().any(|level| *level > 0));
    for _ in 1..SILENT_PULSES {
        sound.listen(wants);
        assert_eq!(sound.hear(0), Some(heard));
    }
    sound.listen(wants);
    assert_eq!(sound.hear(0), Some([0; 8]));
}

#[test]
fn a_new_choice_and_a_rest_forget_what_was_heard() {
    let (mut sound, tap) = listening();
    let hears = |sound: &mut SoundListening| sound.hear(0).unwrap().iter().any(|level| *level > 0);
    let wants = layer(0, HeardForm::Bands, ListenTo::Master);
    let sounded = |sound: &mut SoundListening| {
        sound.listen(wants);
        tap.publish_mono(SignalSource::Master, sine(1_000.0, 1.0), RATE);
        sound.listen(wants);
    };
    sounded(&mut sound);
    assert!(hears(&mut sound));
    sounded(&mut sound);
    sound.listen(layer(0, HeardForm::Bands, ListenTo::Bus(0)));
    assert!(!hears(&mut sound));
    sounded(&mut sound);
    sound.rest();
    assert!(tap.selected().is_empty());
    sound.listen(wants);
    assert!(!hears(&mut sound));
}
