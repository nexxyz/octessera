//! Patches saved before Delay Stamps (0.8.15) gave each Link event row its own Delay and Retrig.
//! Loading one makes the On row's values stamp 1, painted on every tile, when they delay or repeat
//! at all; the Hold and Off rows' values go. A layer left without stamps gets them unpainted from
//! the added keys.

use super::delay_stamps::DELAY_STAMP_COUNT;
use super::{GRID_HEIGHT, GRID_WIDTH};
use serde_json::{json, Value};

pub(super) fn move_link_timing_into_stamps(document: &mut Value) {
    let Some(layers) = document
        .pointer_mut("/runtimeConfig/layers")
        .and_then(Value::as_array_mut)
    else {
        return;
    };
    for link in layers.iter_mut().filter_map(|layer| layer.get_mut("link")) {
        let on = take_row_timing(link);
        // A document that already has stamps only sheds the old keys.
        if on == (json!("0"), json!(0)) || link.get("delayStamps").is_some() {
            continue;
        }
        let mut stamps = vec![json!({ "delay": "0", "retriggerCount": 0 }); DELAY_STAMP_COUNT];
        stamps[0] = json!({ "delay": on.0, "retriggerCount": on.1 });
        link["delayStamps"] = Value::Array(stamps);
        link["delayStampTiles"] = json!(vec![1; GRID_WIDTH * GRID_HEIGHT]);
    }
}

/// Removes every row's Delay and Retrig and returns the On row's, none counting as 0.
fn take_row_timing(link: &mut Value) -> (Value, Value) {
    let mut on = (json!("0"), json!(0));
    let Some(mapping) = link.get_mut("mapping").and_then(Value::as_object_mut) else {
        return on;
    };
    for (row, event) in mapping.iter_mut() {
        let Some(event) = event.as_object_mut() else {
            continue;
        };
        let delay = event.remove("delay");
        let retrig = event.remove("retriggerCount");
        if row == "activate" {
            on = (
                delay.unwrap_or_else(|| json!("0")),
                retrig.unwrap_or_else(|| json!(0)),
            );
        }
    }
    on
}

#[cfg(test)]
mod tests {
    use super::move_link_timing_into_stamps;
    use serde_json::{json, Value};

    fn old_layer(on: (&str, u64), others: (&str, u64)) -> Value {
        let row = |action: &str, (delay, retrig): (&str, u64)| {
            json!({
                "slot": 0,
                "action": action,
                "delay": delay,
                "retriggerCount": retrig
            })
        };
        json!({ "link": { "mapping": {
            "activate": row("note_on", on),
            "stable": row("none", others),
            "deactivate": row("note_off", others),
        } } })
    }

    #[test]
    fn the_on_rows_timing_becomes_stamp_one_painted_everywhere_only_when_it_waits() {
        let mut document = json!({ "runtimeConfig": { "layers": [
            old_layer(("3/8", 2), ("5/8", 1)),
            old_layer(("0", 0), ("1/2", 4)),
            old_layer(("0", 3), ("0", 0)),
            { "link": { "mapping": { "activate": { "slot": 0, "action": "note_on" } } } },
        ] } });
        move_link_timing_into_stamps(&mut document);
        let layers = &document["runtimeConfig"]["layers"];
        assert_eq!(
            layers[0]["link"]["delayStamps"],
            json!([
                { "delay": "3/8", "retriggerCount": 2 },
                { "delay": "0", "retriggerCount": 0 },
                { "delay": "0", "retriggerCount": 0 },
                { "delay": "0", "retriggerCount": 0 },
            ])
        );
        assert_eq!(layers[0]["link"]["delayStampTiles"], json!(vec![1; 64]));
        assert_eq!(layers[2]["link"]["delayStamps"][0]["retriggerCount"], 3);
        assert_eq!(layers[2]["link"]["delayStampTiles"], json!(vec![1; 64]));
        for layer in 0..3 {
            for row in ["activate", "stable", "deactivate"] {
                let event = layers[layer]["link"]["mapping"][row].as_object().unwrap();
                assert!(["delay", "retriggerCount"]
                    .iter()
                    .all(|key| !event.contains_key(*key)));
            }
        }
        for layer in [1, 3] {
            assert!(
                layers[layer]["link"].get("delayStamps").is_none(),
                "layer {layer}: nothing to move"
            );
        }
    }

    #[test]
    fn a_layer_that_already_has_stamps_only_sheds_the_old_keys() {
        let mut layer = old_layer(("3/8", 2), ("0", 0));
        let stamps = json!([{ "delay": "7/8", "retriggerCount": 1 }]);
        layer["link"]["delayStamps"] = stamps.clone();
        layer["link"]["delayStampTiles"] = json!(vec![2; 64]);
        let mut document = json!({ "runtimeConfig": { "layers": [layer] } });
        move_link_timing_into_stamps(&mut document);
        let link = &document["runtimeConfig"]["layers"][0]["link"];
        assert_eq!(link["delayStamps"], stamps);
        assert_eq!(link["delayStampTiles"], json!(vec![2; 64]));
        assert!(link["mapping"]["activate"].get("delay").is_none());
    }
}
