use serde_json::Value;

fn config_at<'a>(config: &'a Value, path: &[&str]) -> Option<&'a Value> {
    path.iter()
        .try_fold(config, |current, key| current.get(*key))
}

pub(super) fn config_number(config: &Value, path: &[&str], fallback: i32) -> i32 {
    config_at(config, path).map_or(fallback, |value| {
        value.as_i64().unwrap_or(i64::from(fallback)) as i32
    })
}

pub(super) fn config_string<'a>(config: &'a Value, path: &[&str], fallback: &'a str) -> &'a str {
    config_at(config, path)
        .and_then(Value::as_str)
        .unwrap_or(fallback)
}
