use super::*;

#[test]
fn merged_defaults_equal_the_generated_files() {
    let generated = |text: &str| serde_json::from_str::<Value>(text).unwrap();
    assert_eq!(
        desktop_default_config(),
        generated(include_str!(
            "../../../../config/generated/desktop/default.json"
        ))
    );
    assert_eq!(
        pi_default_config(),
        generated(include_str!("../../../../config/generated/pi/default.json"))
    );
    assert_eq!(
        pi_default_config(),
        generated(include_str!("../../../../config/default.json"))
    );
}
