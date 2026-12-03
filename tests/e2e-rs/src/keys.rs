//! Key names as the tests write them ("Control+Shift+u", "ArrowDown", "F12", "BracketLeft")
//! and what each browser protocol needs to press them. The layout is US English.

/// One physical key.
#[derive(Clone, Debug)]
pub struct Key {
    /// `KeyboardEvent.key`.
    pub key: String,
    /// `KeyboardEvent.code`.
    pub code: &'static str,
    /// Windows virtual key code, which Chromium wants.
    pub key_code: u32,
    /// The text the key types, empty for keys that type nothing.
    pub text: String,
    /// 1 for the left modifier keys, 0 otherwise.
    pub location: u32,
    /// The WebDriver key value: a private-use code point for named keys, the character otherwise.
    pub webdriver: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Modifier {
    Alt,
    Control,
    Meta,
    Shift,
}

impl Modifier {
    pub fn parse(name: &str) -> Option<Modifier> {
        match name {
            "Alt" => Some(Modifier::Alt),
            "Control" | "Ctrl" => Some(Modifier::Control),
            "Meta" => Some(Modifier::Meta),
            "Shift" => Some(Modifier::Shift),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Modifier::Alt => "Alt",
            Modifier::Control => "Control",
            Modifier::Meta => "Meta",
            Modifier::Shift => "Shift",
        }
    }

    /// Bit of the DevTools `modifiers` field.
    pub fn mask(self) -> u32 {
        match self {
            Modifier::Alt => 1,
            Modifier::Control => 2,
            Modifier::Meta => 4,
            Modifier::Shift => 8,
        }
    }
}

/// (code, unshifted, shifted, key code) of the printable keys.
const PRINTABLE: &[(&str, char, char, u32)] = &[
    ("Backquote", '`', '~', 192),
    ("Digit1", '1', '!', 49),
    ("Digit2", '2', '@', 50),
    ("Digit3", '3', '#', 51),
    ("Digit4", '4', '$', 52),
    ("Digit5", '5', '%', 53),
    ("Digit6", '6', '^', 54),
    ("Digit7", '7', '&', 55),
    ("Digit8", '8', '*', 56),
    ("Digit9", '9', '(', 57),
    ("Digit0", '0', ')', 48),
    ("Minus", '-', '_', 189),
    ("Equal", '=', '+', 187),
    ("BracketLeft", '[', '{', 219),
    ("BracketRight", ']', '}', 221),
    ("Backslash", '\\', '|', 220),
    ("Semicolon", ';', ':', 186),
    ("Quote", '\'', '"', 222),
    ("Comma", ',', '<', 188),
    ("Period", '.', '>', 190),
    ("Slash", '/', '?', 191),
    ("Space", ' ', ' ', 32),
];

const LETTER_CODES: [&str; 26] = [
    "KeyA", "KeyB", "KeyC", "KeyD", "KeyE", "KeyF", "KeyG", "KeyH", "KeyI", "KeyJ", "KeyK", "KeyL", "KeyM", "KeyN",
    "KeyO", "KeyP", "KeyQ", "KeyR", "KeyS", "KeyT", "KeyU", "KeyV", "KeyW", "KeyX", "KeyY", "KeyZ",
];

const FUNCTION_CODES: [&str; 12] = ["F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12"];

fn named(key: &str, code: &'static str, key_code: u32, text: &str, location: u32, webdriver: &str) -> Key {
    Key { key: key.into(), code, key_code, text: text.into(), location, webdriver: webdriver.into() }
}

fn character(code: &'static str, ch: char, key_code: u32) -> Key {
    Key { key: ch.to_string(), code, key_code, text: ch.to_string(), location: 0, webdriver: ch.to_string() }
}

/// The key for a name such as "Enter", "a", "BracketLeft" or "F5". `None` for characters that
/// are not on the layout (they are typed as text instead).
pub fn lookup(name: &str) -> Option<Key> {
    let k = match name {
        "Control" | "Ctrl" => named("Control", "ControlLeft", 17, "", 1, "\u{E009}"),
        "Shift" => named("Shift", "ShiftLeft", 16, "", 1, "\u{E008}"),
        "Alt" => named("Alt", "AltLeft", 18, "", 1, "\u{E00A}"),
        "Meta" => named("Meta", "MetaLeft", 91, "", 1, "\u{E03D}"),
        "Escape" => named("Escape", "Escape", 27, "", 0, "\u{E00C}"),
        "Enter" | "\n" | "\r" => named("Enter", "Enter", 13, "\r", 0, "\u{E007}"),
        "Tab" | "\t" => named("Tab", "Tab", 9, "", 0, "\u{E004}"),
        "Backspace" => named("Backspace", "Backspace", 8, "", 0, "\u{E003}"),
        "Delete" => named("Delete", "Delete", 46, "", 0, "\u{E017}"),
        "ArrowLeft" => named("ArrowLeft", "ArrowLeft", 37, "", 0, "\u{E012}"),
        "ArrowUp" => named("ArrowUp", "ArrowUp", 38, "", 0, "\u{E013}"),
        "ArrowRight" => named("ArrowRight", "ArrowRight", 39, "", 0, "\u{E014}"),
        "ArrowDown" => named("ArrowDown", "ArrowDown", 40, "", 0, "\u{E015}"),
        "Home" => named("Home", "Home", 36, "", 0, "\u{E011}"),
        "End" => named("End", "End", 35, "", 0, "\u{E010}"),
        "PageUp" => named("PageUp", "PageUp", 33, "", 0, "\u{E00E}"),
        "PageDown" => named("PageDown", "PageDown", 34, "", 0, "\u{E00F}"),
        _ => {
            if let Some(i) = FUNCTION_CODES.iter().position(|c| *c == name) {
                let webdriver = char::from_u32(0xE031 + i as u32).unwrap().to_string();
                return Some(Key {
                    key: name.into(),
                    code: FUNCTION_CODES[i],
                    key_code: 112 + i as u32,
                    text: String::new(),
                    location: 0,
                    webdriver,
                });
            }
            // A code name such as "BracketLeft" or "KeyA" stands for the unshifted key.
            if let Some(&(code, ch, _, kc)) = PRINTABLE.iter().find(|p| p.0 == name) {
                return Some(character(code, ch, kc));
            }
            if let Some(i) = LETTER_CODES.iter().position(|c| *c == name) {
                return Some(character(LETTER_CODES[i], (b'a' + i as u8) as char, 65 + i as u32));
            }
            let mut chars = name.chars();
            let (Some(ch), None) = (chars.next(), chars.next()) else { return None };
            if ch.is_ascii_alphabetic() {
                let i = (ch.to_ascii_lowercase() as u8 - b'a') as usize;
                return Some(character(LETTER_CODES[i], ch, 65 + i as u32));
            }
            let &(code, _, _, kc) = PRINTABLE.iter().find(|p| p.1 == ch || p.2 == ch)?;
            return Some(character(code, ch, kc));
        }
    };
    Some(k)
}

/// The key as it is while Shift is held: letters in capitals, digits and punctuation in their
/// shifted form. Keys that have no shifted form stay as they are.
pub fn shifted(key: &Key) -> Key {
    let mut out = key.clone();
    let Some(ch) = key.key.chars().next().filter(|_| key.key.chars().count() == 1) else { return out };
    let up = if ch.is_ascii_lowercase() {
        Some(ch.to_ascii_uppercase())
    } else {
        PRINTABLE.iter().find(|p| p.0 == key.code && p.1 == ch).map(|p| p.2)
    };
    if let Some(up) = up {
        out.key = up.to_string();
        out.text = up.to_string();
        out.webdriver = up.to_string();
    }
    out
}

/// Splits "Control+Shift+u" into its modifiers and the last key. A "+" at the end is the plus key.
pub fn split(combo: &str) -> Vec<&str> {
    if combo == "+" {
        return vec!["+"];
    }
    let mut parts: Vec<&str> = combo.split('+').collect();
    if combo.ends_with("++") {
        parts.pop();
        parts.pop();
        parts.push("+");
    }
    parts
}
