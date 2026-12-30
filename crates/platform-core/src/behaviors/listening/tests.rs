use super::*;

fn hearing(heard: [u8; GRID_WIDTH]) -> BehaviorContext {
    BehaviorContext {
        heard,
        ..BehaviorContext::new()
    }
}

fn stepped<L: Listener>(state: ListeningState<L>, heard: [u8; GRID_WIDTH]) -> ListeningState<L> {
    ListeningState::on_tick(state, &mut hearing(heard))
}

fn pressed<L: Listener>(state: ListeningState<L>, x: usize, y: usize) -> ListeningState<L> {
    let press = DeviceInput::GridPress { x, y };
    ListeningState::on_input(state, press, &mut BehaviorContext::new())
}

/// The lit rows of column `x`, from the bottom.
fn column<L: Listener>(state: &ListeningState<L>, x: usize) -> Vec<usize> {
    let tiles = ListeningState::render_model(state).tiles;
    (0..GRID_HEIGHT)
        .filter(|y| tiles[grid_index(x, *y)])
        .collect()
}

#[test]
fn a_bar_rises_with_its_value_and_silence_is_dark() {
    let silent = ListeningState::<Volumes>::default();
    assert!(!ListeningState::render_model(&silent).tiles.contains(&true));
    let bars = stepped(silent, [0, 1, 16, 17, 64, 112, 113, 127]);
    let heights: Vec<_> = (0..GRID_WIDTH).map(|x| column(&bars, x).len()).collect();
    assert_eq!(heights, [0, 1, 1, 2, 4, 7, 8, 8]);
    assert_eq!(column(&bars, 4), [0, 1, 2, 3]);
}

#[test]
fn a_louder_column_plays_harder_in_all_its_tiles() {
    let bars = stepped(
        ListeningState::<Spectrum>::default(),
        [1, 64, 127, 0, 0, 0, 0, 0],
    );
    let model = ListeningState::render_model(&bars);
    assert_eq!(model.tile_intensity(0, 0), 46);
    assert_eq!(model.tile_intensity(1, 0), model.tile_intensity(1, 3));
    assert_eq!(model.tile_intensity(1, 0), 86);
    assert_eq!(model.tile_intensity(2, 7), 127);
}

#[test]
fn a_bar_plays_only_the_tiles_it_gains_or_loses() {
    let triggers = |state: &ListeningState<Volumes>, y| state.trigger_types[grid_index(0, y)];
    let low = stepped(ListeningState::default(), [32, 0, 0, 0, 0, 0, 0, 0]);
    let high = stepped(low, [48, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(triggers(&high, 1), TileTriggerType::Stable);
    assert_eq!(triggers(&high, 2), TileTriggerType::Activate);
    let fallen = stepped(high, [16, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(triggers(&fallen, 0), TileTriggerType::Stable);
    assert_eq!(triggers(&fallen, 1), TileTriggerType::Deactivate);
    assert_eq!(triggers(&fallen, 2), TileTriggerType::Deactivate);
}

#[test]
fn a_wave_lights_one_tile_per_column_and_plays_harder_away_from_the_middle() {
    let silent = ListeningState::<Waveform>::default();
    let wave = stepped(silent, [0, 32, 64, 96, 127, 96, 64, 32]);
    let rows: Vec<_> = (0..GRID_WIDTH).flat_map(|x| column(&wave, x)).collect();
    assert_eq!(rows, [0, 2, 4, 6, 7, 6, 4, 2]);
    let model = ListeningState::render_model(&wave);
    assert_eq!(model.tile_intensity(2, 4), 45);
    assert!(model.tile_intensity(3, 6) > 80);
    assert_eq!(model.tile_intensity(4, 7), 127);
}

#[test]
fn a_flat_wave_is_dark_and_a_press_lights_its_column_alone() {
    let dark = |state: &ListeningState<Waveform>| state.tiles().iter().all(|lit| !lit);
    let wave = stepped(ListeningState::<Waveform>::default(), [40; GRID_WIDTH]);
    assert!(!dark(&wave));
    let flat = stepped(wave, [64, 63, 64, 65, 64, 64, 63, 64]);
    assert!(dark(&flat));
    let model = ListeningState::render_model(&flat);
    let left: Vec<_> = (0..GRID_WIDTH)
        .filter(|x| flat.trigger_types[grid_index(*x, 2)] == TileTriggerType::Deactivate)
        .map(|x| model.tile_intensity(x, 2))
        .collect();
    let empty_bar = ListeningState::render_model(&ListeningState::<Spectrum>::default());
    assert_eq!(left, [empty_bar.tile_intensity(0, 2); GRID_WIDTH]);
    let touched = pressed(flat, 3, 6);
    for state in [touched.clone(), stepped(touched, [MIDDLE; GRID_WIDTH])] {
        assert_eq!(column(&state, 3), [6]);
        assert_eq!(state.tiles().iter().filter(|lit| **lit).count(), 1);
    }
}

fn a_press_moves_its_column<L: Listener>() {
    for y in 0..GRID_HEIGHT {
        let state = pressed(ListeningState::<L>::default(), 3, y);
        assert_eq!(column(&state, 3).last(), Some(&y));
        assert_eq!(
            state.trigger_types[grid_index(3, y)],
            TileTriggerType::Activate
        );
        let held = stepped(state, L::FORM.silence());
        assert_eq!(column(&held, 3).last(), Some(&y), "the next step keeps it");
        let released = stepped(held, L::FORM.silence());
        assert!(released.tiles().iter().all(|lit| !lit));
    }
}

#[test]
fn a_press_moves_its_column_to_the_tile_through_the_next_step() {
    a_press_moves_its_column::<Spectrum>();
    a_press_moves_its_column::<Volumes>();
    a_press_moves_its_column::<Waveform>();
}

#[test]
fn stop_leaves_the_next_step_to_the_sound() {
    let mut state = pressed(ListeningState::<Volumes>::default(), 2, 5);
    ListeningState::forget_presses_ahead(&mut state);
    assert_eq!(stepped(state, [0; GRID_WIDTH]).values, [0; GRID_WIDTH]);
}

#[test]
fn nothing_of_the_sound_is_saved() {
    let loud = stepped(ListeningState::<Spectrum>::default(), [127; GRID_WIDTH]);
    let saved = ListeningState::save(&loud).unwrap();
    assert_eq!(saved, serde_json::json!({}));
    assert_eq!(
        ListeningState::<Spectrum>::restore(saved).unwrap(),
        ListeningState::default()
    );
}
