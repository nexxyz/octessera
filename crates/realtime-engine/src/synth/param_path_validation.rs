use super::fx_params::FxKind;

pub fn validate_fx_type(kind: &str) -> Result<(), String> {
    if FxKind::parse(kind).is_some() {
        return Ok(());
    }
    Err(format!("unsupported FX type `{kind}`"))
}

pub fn validate_momentary_fx_type(kind: &str) -> Result<(), String> {
    if super::engine::is_momentary_fx_type(kind) {
        return Ok(());
    }
    Err(format!("unsupported momentary FX type `{kind}`"))
}
