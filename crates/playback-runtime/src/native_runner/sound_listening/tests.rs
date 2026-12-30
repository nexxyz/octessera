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
fn every_choice_has_its_own_name_and_a_form_reads_one_it_does_not_offer_as_off() {
    let mut names = std::collections::BTreeSet::new();
    for form in [HeardForm::Volumes, HeardForm::Bands] {
        for choice in ListenTo::choices(form) {
            assert!(names.insert(choice.wire_name()) || choice == ListenTo::Off);
            assert_eq!(ListenTo::from_wire(&choice.wire_name()), Some(choice));
            assert_eq!(choice.heard_as(form), choice);
            assert!(choice.offered_to(form));
        }
    }
    assert_eq!(names.len(), 1 + 2 + 1 + 8 + 4);
    assert_eq!(ListenTo::from_wire("I9"), None);
    assert_eq!(ListenTo::Bus(1).heard_as(HeardForm::Volumes), ListenTo::Off);
    assert_eq!(ListenTo::Buses.heard_as(HeardForm::Wave), ListenTo::Off);
}

#[test]
fn a_behavior_that_only_can_listen_starts_at_off() {
    for form in [HeardForm::Volumes, HeardForm::Bands, HeardForm::Wave] {
        assert_eq!(ListenTo::start(Some(form), false), ListenTo::Off);
        assert_ne!(ListenTo::start(Some(form), true), ListenTo::Off);
    }
    assert_eq!(ListenTo::start(None, true), ListenTo::Off);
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
fn volumes_are_the_loudest_since_the_last_step() {
    let (mut sound, tap) = listening();
    let wants = layer(0, HeardForm::Volumes, ListenTo::Instruments);
    sound.listen(wants);
    let play = |sound: &mut SoundListening, peak| {
        tap.raise_peak(SignalSource::Instrument(0), peak);
        tap.raise_peak(SignalSource::Instrument(7), 0.0);
        sound.listen(wants);
    };
    play(&mut sound, 1.0);
    play(&mut sound, 0.1);
    assert_eq!(sound.hear(0).unwrap(), [127, 0, 0, 0, 0, 0, 0, 0]);
    let quiet = sound.hear(0).unwrap()[0];
    assert!((78..=82).contains(&quiet), "nothing came since: the newest");
    play(&mut sound, 1.0);
    sound.stand_still(0);
    play(&mut sound, 0.01);
    sound.stand_still(0);
    let still = sound.hear(0).unwrap()[0];
    assert!(
        (31..=35).contains(&still),
        "only the newest while it stands"
    );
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
fn each_block_is_heard_once_and_the_same_whoever_else_listens() {
    let source = SignalSource::Instrument(4);
    let to = ListenTo::Instrument(4);
    let heard = |others: bool| {
        let (mut sound, tap) = listening();
        let mut readings = Vec::new();
        for pulse in 0..40_u32 {
            let mut wants = layer(0, HeardForm::Bands, to);
            if others {
                wants[1] = Some((HeardForm::Wave, to));
                wants[2] = Some((HeardForm::Bands, ListenTo::Master));
                wants[3] = (pulse > 9).then_some((HeardForm::Bands, to));
            }
            sound.listen(wants);
            readings.push((sound.heard[0].loudest.is_some(), sound.hear(0)));
            tap.publish_mono(source, sine(50.0 * pulse as f32, 0.5).take(500), RATE);
        }
        readings
    };
    let alone = heard(false);
    assert_eq!(
        alone.iter().filter(|(new, _)| *new).count(),
        38 * 500 / 2048
    );
    assert_eq!(alone, heard(true));
}

#[test]
fn the_worker_brings_a_reading_and_gets_no_job_without_a_new_block() {
    let (_, tap) = listening();
    let mut sound = SoundListening::with_analyzer(tap, Analyzer::started(tap));
    let wants = layer(6, HeardForm::Bands, ListenTo::Bus(1));
    sound.analyzer.wait_idle();
    sound.listen(wants);
    let mut taken = Vec::new();
    let mut bands = [0; 8];
    for samples in [2048, 100, 1948, 100] {
        tap.publish_mono(SignalSource::Bus(1), sine(187.5, 0.5).take(samples), RATE);
        sound.listen(wants);
        sound.analyzer.wait_idle();
        sound.listen(wants);
        taken.push(sound.heard[6].loudest.is_some());
        bands = sound.hear(6).unwrap();
    }
    assert_eq!(taken, [true, false, true, false]);
    assert_eq!((0..8).max_by_key(|band| bands[*band]), Some(2), "{bands:?}");
}

#[test]
fn a_signal_that_goes_on_in_silence_is_heard_as_silence() {
    for form in [HeardForm::Bands, HeardForm::Wave] {
        let (mut sound, tap) = listening();
        let wants = layer(0, form, ListenTo::Master);
        sound.listen(wants);
        for amplitude in [1.0, 0.0] {
            tap.publish_mono(SignalSource::Master, sine(1_000.0, amplitude), RATE);
            sound.listen(wants);
            sound.listen(wants);
            let silent = sound.hear(0) == Some(form.silence());
            assert_eq!(silent, amplitude == 0.0, "{form:?}");
        }
    }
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

/// Prints what listening costs, on the runtime thread and in analysis, over a minute of sound; run
/// with `cargo test --release -p playback-runtime --lib listening_cost_by_tempo -- --ignored
/// --nocapture`.
#[test]
#[ignore = "release-mode micro-benchmark"]
fn listening_cost_by_tempo() {
    for form in [HeardForm::Bands, HeardForm::Wave, HeardForm::Volumes] {
        for (sources, bpm) in [1, 8]
            .into_iter()
            .flat_map(|n| [60, 120, 240].map(|bpm| (n, bpm)))
        {
            let wants = std::array::from_fn(|index| match form {
                HeardForm::Volumes => Some((form, ListenTo::Instruments)),
                _ => Some((form, ListenTo::Instrument(index % sources))),
            });
            let pulses = bpm * 24;
            let [runtime, analysis] = [true, false].map(|worker| {
                let (mut sound, tap) = listening();
                if worker {
                    sound = SoundListening::with_analyzer(tap, Analyzer::started(tap));
                }
                let mut spent = Vec::new();
                let mut readings = 0;
                for _ in 0..pulses {
                    for slot in 0..sources {
                        let source = SignalSource::Instrument(slot);
                        let samples = (RATE * 60 / pulses) as usize;
                        tap.publish_mono(source, std::iter::repeat_n(0.5, samples), RATE);
                        tap.raise_peak(source, 0.5);
                    }
                    let started = std::time::Instant::now();
                    sound.listen(wants);
                    spent.push(started.elapsed().as_secs_f64() * 1e6);
                    sound.analyzer.wait_idle();
                    readings += usize::from(sound.heard[0].loudest.take().is_some());
                }
                (spent, (readings * sources) as f64 / 60.0)
            });
            let analysis_ms = analysis.0.iter().sum::<f64>() / 60e3;
            let mut runtime = runtime.0;
            runtime.sort_by(f64::total_cmp);
            println!(
                "{form:?}, {sources} sources, {bpm} BPM: {:.0} readings and {analysis_ms:.2} ms analysis a second; a pulse on the runtime thread: median {:.2} us, worst {:.1} us",
                analysis.1,
                runtime[runtime.len() / 2],
                runtime[runtime.len() - 1],
            );
        }
    }
}
