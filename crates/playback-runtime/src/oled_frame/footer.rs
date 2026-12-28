use platform_core::palette;

use super::aux_cap::draw_aux_cap;
use super::font::PixelFont;
use super::model::{
    OledAuxCap, OledAuxHint, OledHintLabel, OledTransportFlash, OledTransportIcon,
    INDICATOR_FADE_LEVELS,
};
use super::pixels::{draw_mask, fill_rect, rgb565, scale};
use super::OledPresentationInput;

const ICON_Y: usize = 119;
const RECORDING_X: usize = 109;
const TRANSPORT_X: usize = 115;
const EVENT_DOT_X: usize = 123;
const QUEUED_X: usize = 121;
const QUEUED_Y: usize = ICON_Y - 1;
/// Hints and the toast end at or before this column, left of the recording disc.
pub(super) const HINT_RIGHT: usize = 107;
pub(super) const HINT_SLOT_X: [usize; 3] = [0, 37, 74];
const HINT_CAP_Y: usize = 118;
const HINT_LABEL_OFFSET: usize = 9;
const HINT_SINGLE_Y: usize = 119;
const HINT_CLICK_Y: usize = 115;
const HINT_TURN_Y: usize = 123;
const TOAST_Y: usize = 115;
/// The toast box's height: it reaches the bottom edge.
const TOAST_ROWS: usize = 128 - TOAST_Y;
const TOAST_TEXT_X: usize = 4;
const TOAST_TEXT_Y: usize = 117;
/// The 3x5 play triangle: the footer's transport icon and a sounding sample preview's row mark.
pub(super) const PLAY: [u8; 5] = [0b100, 0b110, 0b111, 0b110, 0b100];
const DISC: [u8; 5] = [0b01110, 0b11111, 0b11111, 0b11111, 0b01110];
const DIAMOND: [u8; 5] = [0b00100, 0b01110, 0b11111, 0b01110, 0b00100];
/// The event diamond while the queued ring stands around it.
const SMALL_DIAMOND: [u8; 5] = [0b00000, 0b01000, 0b11100, 0b01000, 0b00000];
/// A `Q` around the event diamond, while a change waits for its step, beat or bar.
const QUEUED: [u8; 7] = [
    0b0011100, 0b0100010, 0b1000001, 0b1000001, 0b1000001, 0b0100010, 0b0011101,
];

pub(super) fn draw_footer(frame: &mut [u8], input: &OledPresentationInput) {
    draw_transport_icon(frame, input);
    let diamond = if input.change_queued {
        draw_mask(
            frame,
            &QUEUED,
            7,
            QUEUED_X,
            QUEUED_Y,
            rgb565(palette::WHITE),
        );
        &SMALL_DIAMOND
    } else {
        &DIAMOND
    };
    let level = input.event_dot_level.min(INDICATOR_FADE_LEVELS);
    if level > 0 {
        let fade = 1.0 / f32::from(1_u8 << (INDICATOR_FADE_LEVELS - level));
        let color = rgb565(scale(palette::WHITE, fade));
        draw_mask(frame, diamond, 5, EVENT_DOT_X, ICON_Y, color);
    }
    let hints = if input.aux_shift_layer {
        &input.aux_hints.shift
    } else {
        &input.aux_hints.normal
    };
    if input.display.aux_view.is_none() {
        draw_hints(
            frame,
            input.display.small_font.small(),
            hints,
            input.aux_shift_layer,
        );
    }
    if input.recording_active {
        let level = if input.recording_pulse_dim { 0.5 } else { 1.0 };
        let red = rgb565(scale(palette::BEHAVIOR_PRIMARY_RED, level));
        draw_mask(frame, &DISC, 5, RECORDING_X, ICON_Y, red);
    }
    let (toast, rows) = match &input.animation.toast {
        Some(slide) => (slide.text.as_str(), slide.visible_rows.min(TOAST_ROWS)),
        None => (input.display.toast.as_str(), TOAST_ROWS),
    };
    if !toast.is_empty() && rows > 0 {
        let drop = TOAST_ROWS - rows;
        fill_rect(frame, 0, TOAST_Y + drop, HINT_RIGHT + 1, rows, 0);
        let white = rgb565(palette::WHITE);
        input.display.main_font.main().draw_fitted(
            frame,
            toast,
            HINT_RIGHT + 1 - TOAST_TEXT_X,
            TOAST_TEXT_X,
            TOAST_TEXT_Y + drop,
            white,
        );
    }
}

fn draw_transport_icon(frame: &mut [u8], input: &OledPresentationInput) {
    let rgb = match (&input.transport.icon, &input.transport.flash) {
        (OledTransportIcon::Play, OledTransportFlash::Measure) => palette::GREEN,
        (OledTransportIcon::Play, OledTransportFlash::Beat) => palette::YELLOW,
        (OledTransportIcon::Stop, _) => palette::MAGENTA,
        (OledTransportIcon::Pause, _) => palette::BLUE,
        _ => palette::WHITE,
    };
    let color = rgb565(rgb);
    match input.transport.icon {
        OledTransportIcon::Play => draw_mask(frame, &PLAY, 3, TRANSPORT_X + 2, ICON_Y, color),
        OledTransportIcon::Pause => {
            fill_rect(frame, TRANSPORT_X, ICON_Y, 2, 5, color);
            fill_rect(frame, TRANSPORT_X + 3, ICON_Y, 2, 5, color);
        }
        _ => fill_rect(frame, TRANSPORT_X, ICON_Y, 5, 5, color),
    }
}

/// Where one hint's labels go, click above turn when both exist: `(label, is click, top row)`.
pub(super) fn hint_label_rows(hint: &OledAuxHint) -> [Option<(&OledHintLabel, bool, usize)>; 2] {
    match (&hint.turn, &hint.click) {
        (Some(turn), Some(click)) => [
            Some((click, true, HINT_CLICK_Y)),
            Some((turn, false, HINT_TURN_Y)),
        ],
        (Some(turn), None) => [Some((turn, false, HINT_SINGLE_Y)), None],
        (None, Some(click)) => [Some((click, true, HINT_SINGLE_Y)), None],
        (None, None) => [None, None],
    }
}

/// The last column a slot's labels may use: up to the hint area's end, or 2 px before the
/// next slot that shows a hint; empty neighbours lend their space.
pub(super) fn hint_label_right(hints: &[OledAuxHint; 3], slot: usize) -> usize {
    hints
        .iter()
        .enumerate()
        .skip(slot + 1)
        .find(|(_, hint)| hint.turn.is_some() || hint.click.is_some())
        .map_or(HINT_RIGHT, |(next, _)| HINT_SLOT_X[next] - 2)
}

fn draw_hints(frame: &mut [u8], font: &PixelFont, hints: &[OledAuxHint; 3], shift: bool) {
    for (slot, hint) in hints.iter().enumerate() {
        let Some(cap_label) = hint.turn.as_ref().or(hint.click.as_ref()) else {
            continue;
        };
        let x = HINT_SLOT_X[slot];
        let cap = OledAuxCap {
            encoder: slot as u8 + 1,
            shift,
        };
        draw_aux_cap(frame, x, HINT_CAP_Y, cap, cap_label.color);
        let label_x = x + HINT_LABEL_OFFSET;
        let room = hint_label_right(hints, slot) + 1 - label_x;
        for (label, click, top) in hint_label_rows(hint).into_iter().flatten() {
            let color = label.color;
            let suffix = if click { "!" } else { "" };
            let label_room = room.saturating_sub(font.advance(suffix));
            let pen = draw_hint_label(frame, font, &label.text, label_x, top, label_room, color);
            font.draw(frame, suffix, pen, top, color);
        }
    }
}

/// Draws as much of a hint label as `room` allows: whole when it fits, else with vowels inside
/// words dropped from the right, then cut. Returns the pen.
fn draw_hint_label(
    frame: &mut [u8],
    font: &PixelFont,
    text: &str,
    x: usize,
    top: usize,
    room: usize,
    color: u16,
) -> usize {
    let shortened = shortened_hint(text, room, font);
    let label = shortened.as_deref().unwrap_or(text);
    let fit = font.fit(label, room, "");
    font.draw(frame, &label[..fit.end], x, top, color)
}

/// `text` with lower-case vowels inside words dropped from the right until it fits `room`
/// pixels; `None` when it already fits.
pub(super) fn shortened_hint(text: &str, room: usize, font: &PixelFont) -> Option<String> {
    let width = font.width(text);
    (width > room)
        .then(|| without_inner_vowels(text, width - room, |ch| usize::from(font.glyph(ch).advance)))
}

/// `text` with lower-case vowels inside words dropped from the right until they free `excess`
/// of the width `advance` gives each character, or none are left: the footer hints' short form.
pub(crate) fn without_inner_vowels(
    text: &str,
    excess: usize,
    advance: impl Fn(char) -> usize,
) -> String {
    let mut freed = 0;
    let mut chars = text.chars().collect::<Vec<_>>();
    let mut index = chars.len();
    while freed < excess && index > 1 {
        index -= 1;
        let inside_word = chars[index - 1].is_alphanumeric();
        if inside_word && matches!(chars[index], 'a' | 'e' | 'i' | 'o' | 'u') {
            freed += advance(chars[index]);
            chars.remove(index);
        }
    }
    chars.into_iter().collect()
}
