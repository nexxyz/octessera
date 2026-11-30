use super::{close_input, plug_changed, port_ids, port_position};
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

    assert_eq!(plug_changed(&connected, &both), None);
    assert_eq!(plug_changed(&connected, &pads), Some("name:Keys".into()));
    assert_eq!(plug_changed(&missing, &pads), None);
    assert_eq!(plug_changed(&missing, &both), Some("name:Keys".into()));
    assert_eq!(plug_changed::<()>(&None, &pads), None);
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
