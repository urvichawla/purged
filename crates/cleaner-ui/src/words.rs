use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use crate::theme::Platform;

const WINDOWS: &[(&str, &str)] = &[
    ("Moving to Trash", "Moving to Recycle Bin"),
    ("Move to Trash", "Move to Recycle Bin"),
    ("Open Trash", "Open Recycle Bin"),
    ("Empty Trash", "Empty Recycle Bin"),
    ("the Trash", "the Recycle Bin"),
    ("Show in Finder", "Show in File Explorer"),
    ("Scan Mac", "Scan PC"),
    ("from your Library", "from AppData"),
    ("macOS", "Windows"),
    ("Open at Login", "Start at Sign-in"),
    ("Login Items", "Sign-in Items"),
    ("Login item", "Sign-in item"),
    ("at login", "at sign-in"),
    ("the login setting", "the sign-in setting"),
    ("Opens at login", "Opens at sign-in"),
];

fn platform() -> Platform {
    static PLATFORM: OnceLock<Platform> = OnceLock::new();
    *PLATFORM.get_or_init(Platform::current)
}

pub fn translate(text: &str, platform: Platform) -> String {
    match platform {
        Platform::MacOs => text.to_string(),
        Platform::Windows => WINDOWS
            .iter()
            .fold(text.to_string(), |text, (mac, win)| text.replace(mac, win)),
    }
}

pub fn local(text: &'static str) -> &'static str {
    if platform() == Platform::MacOs {
        return text;
    }
    static CACHE: OnceLock<Mutex<HashMap<&'static str, &'static str>>> = OnceLock::new();
    let mut cache = CACHE
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    cache
        .entry(text)
        .or_insert_with(|| Box::leak(translate(text, Platform::Windows).into_boxed_str()))
}

pub fn local_string(text: String) -> String {
    match platform() {
        Platform::MacOs => text,
        windows => translate(&text, windows),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_words_replace_mac_words() {
        assert_eq!(
            translate("Move 2 GB to the Trash?", Platform::Windows),
            "Move 2 GB to the Recycle Bin?"
        );
        assert_eq!(
            translate("Ask Before Moving to Trash", Platform::Windows),
            "Ask Before Moving to Recycle Bin"
        );
        assert_eq!(
            translate("Show in Finder", Platform::Windows),
            "Show in File Explorer"
        );
        assert_eq!(translate("Move to Trash", Platform::MacOs), "Move to Trash");
    }
}
