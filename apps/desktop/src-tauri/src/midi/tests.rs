use super::{close_input, keep_picked, plug_changed, port_ids, port_position, worth_reporting};
use std::cell::RefCell;

fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| name.to_string()).collect()
}

#[test]
fn port_ids_are_names_with_an_occurrence_suffix_for_duplicates() {
    assert_eq!(
        port_ids(&names(&["Synth", "Drums", "Synth"])),
        ["name:Synth", "name:Drums", "name:Synth#1"]
    );
}

#[test]
fn a_saved_port_is_found_by_name_after_the_ports_reorder() {
    let before = names(&["Synth", "Drums"]);
    let saved = port_ids(&before)[1].clone();

    let after = names(&["Drums", "Keys", "Synth"]);

    assert_eq!(port_position(&saved, &after), Some(0));
    assert_eq!(port_position("name:Synth", &after), Some(2));
}

#[test]
fn a_missing_or_list_position_id_finds_no_port() {
    let ports = names(&["Synth", "Drums"]);

    assert_eq!(port_position("name:Keys", &ports), None);
    assert_eq!(port_position("0", &ports), None);
}

fn all_notes_off() -> Vec<Vec<u8>> {
    (0..16)
        .map(|channel| vec![0xB0 | channel, 123, 0])
        .collect()
}

#[test]
fn a_picked_notes_in_port_is_picked_again_when_its_device_is_unplugged_or_comes_back() {
    let connected = Some(("name:Keys".to_string(), Some(())));
    let missing = Some(("name:Keys".to_string(), None::<()>));
    let both = names(&["name:Keys", "name:Pads"]);
    let pads = names(&["name:Pads"]);

    let keys_connected = ("name:Keys".to_string(), true);
    let keys_missing = ("name:Keys".to_string(), false);

    assert_eq!(plug_changed(&connected, &keys_connected, &both), None);
    assert_eq!(
        plug_changed(&connected, &keys_connected, &pads),
        Some("name:Keys".into())
    );
    assert_eq!(plug_changed(&missing, &keys_missing, &pads), None);
    assert_eq!(
        plug_changed(&missing, &keys_missing, &both),
        Some("name:Keys".into())
    );
    assert_eq!(plug_changed::<()>(&None, &keys_missing, &pads), None);
}

/// A port picked and plugged in while the inputs were being listed is left alone.
#[test]
fn a_port_picked_during_the_listing_is_not_picked_again() {
    let connected = Some(("name:Keys".to_string(), Some(())));
    let pads_connected = Some(("name:Pads".to_string(), Some(())));
    let listed = names(&["name:Keys", "name:Pads"]);

    assert_eq!(
        plug_changed(&connected, &("name:Keys".into(), false), &listed),
        None
    );
    assert_eq!(
        plug_changed(&pads_connected, &("name:Keys".into(), false), &listed),
        None
    );
}

#[test]
fn a_replaced_notes_in_port_lets_its_keys_up_and_none_sends_nothing() {
    let sent = RefCell::new(Vec::new());
    let handler = |bytes| sent.borrow_mut().push(bytes);
    let mut slot = Some(("name:Keys".to_string(), None::<()>));

    close_input(&mut slot, &handler);
    assert!(sent.borrow().is_empty());

    slot = Some(("name:Keys".to_string(), Some(())));
    close_input(&mut slot, &handler);
    assert!(slot.is_none());
    assert_eq!(*sent.borrow(), all_notes_off());
}

#[test]
fn a_picked_port_that_failed_to_open_stays_picked_for_the_next_check() {
    let mut slot: Option<(String, Option<()>)> = None;

    let result = keep_picked(&mut slot, "name:Keys".into(), Err("busy".into()));

    assert_eq!(result, Err("busy".into()));
    assert_eq!(slot, Some(("name:Keys".into(), None)));
}

/// A port listed but held by another program fails to reopen on every check; only a change in
/// how the reopen turns out is reported.
#[test]
fn a_failed_reopen_is_reported_only_when_its_outcome_changes() {
    let mut reported = None;
    let busy = Err::<bool, String>("port busy".into());
    assert!(worth_reporting(&mut reported, "name:Keys", &busy));
    assert!(!worth_reporting(&mut reported, "name:Keys", &busy));
    assert!(worth_reporting(&mut reported, "name:Keys", &Ok(true)));
    assert!(worth_reporting(&mut reported, "name:Keys", &busy));
    assert!(worth_reporting(&mut reported, "name:Pads", &busy));
}

/// A menu pick reopens the port without the watch seeing it, so every plug change the watch sees is
/// reported, even one that turns out as the last it reported.
#[test]
fn every_plug_change_is_reported_even_when_it_matches_the_last_report() {
    let mut reported = None;
    assert!(worth_reporting(&mut reported, "name:Keys", &Ok(false)));
    assert!(worth_reporting(&mut reported, "name:Keys", &Ok(false)));
    assert!(worth_reporting(&mut reported, "name:Keys", &Ok(true)));
    assert!(worth_reporting(&mut reported, "name:Keys", &Ok(true)));
}
