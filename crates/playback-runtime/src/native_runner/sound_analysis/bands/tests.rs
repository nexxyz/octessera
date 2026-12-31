use super::*;

const SIZE: usize = 2048;
const RATE: u32 = 48_000;
const BANDS: usize = 62;

fn sine(hz: f32, amplitude: f32) -> Vec<f32> {
    (0..SIZE)
        .map(|index| amplitude * (std::f32::consts::TAU * hz * index as f32 / RATE as f32).sin())
        .collect()
}

fn loudest(levels: &[u8]) -> usize {
    (0..levels.len())
        .max_by_key(|index| levels[*index])
        .unwrap()
}

fn band_of(hz: f32, count: usize) -> usize {
    let span = (RATE as f32 / 2.0 / LOW_HZ).ln();
    ((hz / LOW_HZ).ln() / span * count as f32) as usize
}

#[test]
fn the_fft_puts_a_bin_centred_sine_into_its_bin_at_a_quarter_of_the_size() {
    let mut fft = Fft::new(SIZE);
    let hz = 64.0 * RATE as f32 / SIZE as f32;
    let magnitudes: Vec<f32> = fft
        .powers(&sine(hz, 1.0))
        .iter()
        .map(|power| power.sqrt())
        .collect();
    assert_eq!(magnitudes.len(), SIZE / 2);
    assert!((magnitudes[64] - SIZE as f32 / 4.0).abs() < 1.0);
    assert!(magnitudes[63] > 100.0 && magnitudes[65] > 100.0);
    assert!(magnitudes
        .iter()
        .enumerate()
        .all(|(bin, magnitude)| (63..=65).contains(&bin) || *magnitude < 0.5));
}

#[test]
fn the_fft_matches_the_sum_it_stands_for() {
    for size in [8, 16, 64] {
        let samples: Vec<f32> = (0..size).map(|at| ((at * at) as f32 * 0.7).sin()).collect();
        for (bin, power) in Fft::new(size).powers(&samples).iter().enumerate() {
            let (mut re, mut im) = (0.0, 0.0);
            for (at, sample) in samples.iter().enumerate() {
                let turn = std::f32::consts::TAU * at as f32 / size as f32;
                let weighted = sample * (0.5 - 0.5 * turn.cos());
                re += weighted * (turn * bin as f32).cos();
                im -= weighted * (turn * bin as f32).sin();
            }
            assert!(
                (power - (re * re + im * im)).abs() < 1.0e-3,
                "{size}: {bin}"
            );
        }
    }
}

#[test]
fn log_bars_light_the_band_of_a_tone_and_sit_near_zero_elsewhere() {
    let mut bands = BandLevels::new(SIZE);
    let mut levels_of = |samples: &[f32]| {
        let mut levels = [0; BANDS];
        bands.read(samples, RATE, &mut levels);
        levels
    };
    for hz in [110.0, 1_000.0, 6_000.0, 18_000.0] {
        let levels = levels_of(&sine(hz, 1.0));
        let band = loudest(&levels);
        assert!(band.abs_diff(band_of(hz, BANDS)) <= 2, "{hz} Hz in {band}");
        assert!(levels[band] > 240, "{hz} Hz at {}", levels[band]);
        let far = levels
            .iter()
            .enumerate()
            .filter(|(index, _)| hz > 500.0 && index.abs_diff(band) > 12)
            .all(|(_, level)| *level < 60);
        assert!(far, "{hz} Hz: {levels:?}");
    }
    let quiet = levels_of(&sine(1_000.0, 0.01));
    let band = loudest(&quiet);
    assert!((55..=70).contains(&quiet[band]), "{}", quiet[band]);
}
