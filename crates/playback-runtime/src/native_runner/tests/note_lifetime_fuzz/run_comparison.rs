//! Compares what two runs of one seed's script sound like, by the call that played each voice.

use std::collections::BTreeMap;

/// The first call and voice that sound otherwise in `other` than in `lines`, with what each
/// run heard of it.
pub(super) fn first_difference(lines: &[String], other: &[String]) -> Option<String> {
    let ((calls, order), (others, _)) = (by_call(lines), by_call(other));
    let none = BTreeMap::new();
    order.iter().chain(others.keys()).find_map(|at| {
        let voices = calls.get(at).unwrap_or(&none);
        let other = others.get(at).unwrap_or(&none);
        let voice = voices
            .keys()
            .chain(other.keys())
            .find(|voice| !sounds_alike(voice, voices, other))?;
        let (heard, otherwise) = (voices.get(voice), other.get(voice));
        Some(format!("{at}, {voice}: {heard:?} vs {otherwise:?}"))
    })
}

/// Each voice's starts and ends in order, each with when it sounds, in nanoseconds.
type Voices = BTreeMap<String, Vec<(String, u64)>>;

/// What the sinks heard of each voice, by the call of the script that played it, and the calls
/// in the order they first sounded: a clock read's place within its step goes, so reads of
/// several pulses and the pulses they stand for compare alike.
type Heard = (BTreeMap<String, Voices>, Vec<String>);

fn by_call(lines: &[String]) -> Heard {
    let (mut calls, mut order) = (BTreeMap::new(), Vec::new());
    for line in lines {
        let (at, words) = line.split_once(": ").unwrap_or((line, ""));
        let call = at.split('+').next().unwrap_or(at).to_string();
        let mut when = 0;
        let mut heard = Vec::new();
        for word in words.split(' ') {
            match word.strip_prefix('@') {
                Some(nanos) => when = nanos.parse().unwrap(),
                None => heard.push((word, when)),
            }
        }
        if heard.is_empty() {
            continue;
        }
        let voices: &mut Voices = calls.entry(call.clone()).or_insert_with(|| {
            order.push(call);
            BTreeMap::new()
        });
        for (word, when) in heard {
            let name = word.trim_start_matches(['+', '-']);
            let parts = if name.starts_with('t') { 3 } else { 2 };
            let voice = name.split('.').take(parts).collect::<Vec<_>>().join(".");
            voices
                .entry(voice)
                .or_default()
                .push((word.to_string(), when));
        }
    }
    (calls, order)
}

/// Whether `voice` sounds alike in two runs: the same starts and ends in order, each within the
/// 2 ns a pulse's place is rounded by.
fn sounds_alike(voice: &str, voices: &Voices, other: &Voices) -> bool {
    let words = voices.get(voice).map_or(&[][..], Vec::as_slice);
    let others = other.get(voice).map_or(&[][..], Vec::as_slice);
    words.len() == others.len()
        && (words.iter().zip(others))
            .all(|((word, when), (other, at))| word == other && when.abs_diff(*at) <= 2)
}
