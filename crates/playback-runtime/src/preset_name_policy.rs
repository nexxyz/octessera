use store_files::is_valid_preset_name;

pub fn clean_preset_name(name: &str) -> String {
    let trimmed = name.trim();
    if is_valid_preset_name(trimmed) {
        trimmed.into()
    } else {
        fresh_preset_name()
    }
}

pub fn fresh_preset_name() -> String {
    use chrono::{Datelike, Local, Timelike};
    let now = Local::now();
    format!(
        "{:04}-{:02}-{:02}-{:02}{:02}{:02}",
        now.year(),
        now.month(),
        now.day(),
        now.hour(),
        now.minute(),
        now.second()
    )
}
