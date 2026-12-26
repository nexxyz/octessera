use super::NativeRunner;

impl NativeRunner {
    /// Marks the desktop output the sound plays on; a picked output the computer does not have
    /// stays listed as missing.
    pub(super) fn apply_audio_output_status(
        &mut self,
        outputs: Vec<String>,
        picked: Option<String>,
        playing: Option<&str>,
        message: Option<String>,
    ) {
        let missing = picked
            .filter(|name| !outputs.contains(name))
            .map(|name| (name.clone(), format!("Missing: {name}"), false));
        self.audio_out = outputs
            .into_iter()
            .map(|name| (name.clone(), name.clone(), playing == Some(name.as_str())))
            .chain(missing)
            .collect();
        self.menu.show_audio_out(&self.audio_out);
        if let Some(message) = message {
            self.show_toast(message);
        }
    }
}
