//! What the two browser protocols have to do for a page: navigate, evaluate a script, press
//! keys and move the mouse. Everything above this (locators, expectations, key names) is the
//! same for both browsers and lives in `page.rs`.

use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use serde_json::{Value, json};

use crate::keys::Key;
use crate::ws::Conn;

/// A console message of the page: its type ("error", "warning", "log", ...) and text.
#[derive(Clone, Debug)]
pub struct ConsoleMessage {
    pub kind: String,
    pub text: String,
}

/// What the protocol events told us about the page.
#[derive(Default)]
pub struct Shared {
    pub console: Mutex<Vec<ConsoleMessage>>,
    /// Uncaught exceptions and unhandled rejections.
    pub errors: Mutex<Vec<String>>,
    loads: Mutex<u64>,
    loaded: Condvar,
}

impl Shared {
    pub fn on_cdp_event(&self, event: &Value) {
        let params = &event["params"];
        match event["method"].as_str().unwrap_or("") {
            "Runtime.consoleAPICalled" => {
                let kind = match params["type"].as_str().unwrap_or("log") {
                    "warning" => "warning",
                    "error" | "assert" => "error",
                    other => other,
                };
                let text: Vec<String> = params["args"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|a| match a.get("value") {
                        Some(Value::String(s)) => s.clone(),
                        Some(v) => v.to_string(),
                        None => a["description"].as_str().unwrap_or("").to_string(),
                    })
                    .collect();
                self.console.lock().unwrap().push(ConsoleMessage { kind: kind.to_string(), text: text.join(" ") });
            }
            "Log.entryAdded" => {
                let entry = &params["entry"];
                let kind = match entry["level"].as_str().unwrap_or("info") {
                    "warning" => "warning",
                    "error" => "error",
                    _ => "log",
                };
                // The URL of a failed request is in a field of its own; it belongs in the text.
                let text = format!("{} {}", entry["text"].as_str().unwrap_or(""), entry["url"].as_str().unwrap_or(""))
                    .trim()
                    .to_string();
                self.console.lock().unwrap().push(ConsoleMessage { kind: kind.to_string(), text });
            }
            "Runtime.exceptionThrown" => {
                let details = &params["exceptionDetails"];
                let text =
                    details["exception"]["description"].as_str().or(details["text"].as_str()).unwrap_or("exception");
                self.errors.lock().unwrap().push(text.to_string());
            }
            "Page.loadEventFired" => {
                *self.loads.lock().unwrap() += 1;
                self.loaded.notify_all();
            }
            _ => {}
        }
    }

    pub fn on_bidi_event(&self, event: &Value) {
        if event["method"] != "log.entryAdded" {
            return;
        }
        let entry = &event["params"];
        let text = entry["text"].as_str().unwrap_or("").to_string();
        match entry["type"].as_str().unwrap_or("") {
            "javascript" => {
                if entry["level"] == "error" {
                    self.errors.lock().unwrap().push(text);
                }
            }
            _ => {
                let kind = match entry["method"].as_str().or(entry["level"].as_str()).unwrap_or("log") {
                    "warn" | "warning" => "warning",
                    "error" => "error",
                    _ => "log",
                };
                self.console.lock().unwrap().push(ConsoleMessage { kind: kind.to_string(), text });
            }
        }
    }
}

pub enum Driver {
    Cdp { conn: Arc<Conn>, session: String, shared: Arc<Shared> },
    Bidi { conn: Arc<Conn>, context: String },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Button {
    Left,
    Right,
}

impl Button {
    fn cdp(self) -> &'static str {
        match self {
            Button::Left => "left",
            Button::Right => "right",
        }
    }

    fn bidi(self) -> u32 {
        match self {
            Button::Left => 0,
            Button::Right => 2,
        }
    }

    /// Bit of the DevTools `buttons` field.
    pub fn mask(self) -> u32 {
        match self {
            Button::Left => 1,
            Button::Right => 2,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MouseKind {
    Move,
    Down,
    Up,
}

#[derive(Clone, Copy, Debug)]
pub struct MouseAction {
    pub kind: MouseKind,
    pub x: f64,
    pub y: f64,
    /// The button of a press or release; for a move, the button held down, if any.
    pub button: Option<Button>,
    /// Buttons held after this action.
    pub buttons: u32,
    pub click_count: u32,
    pub modifiers: u32,
}

#[derive(Clone, Debug)]
pub struct KeyAction {
    pub down: bool,
    pub key: Key,
    /// Modifiers held while the key is pressed (the key itself included if it is one).
    pub modifiers: u32,
    pub repeat: bool,
}

impl Driver {
    pub fn navigate(&self, url: &str) -> Result<(), String> {
        match self {
            Driver::Cdp { conn, session, shared } => {
                let before = *shared.loads.lock().unwrap();
                let r = conn.call("Page.navigate", json!({ "url": url }), Some(session))?;
                if let Some(error) = r.get("errorText") {
                    return Err(format!("navigation to {url} failed: {error}"));
                }
                // The load event normally arrives as an event; the page's own state is checked
                // as well, in case the event was delivered before this call looked for it.
                let start = std::time::Instant::now();
                loop {
                    {
                        let guard = shared.loads.lock().unwrap();
                        let (guard, _) = shared
                            .loaded
                            .wait_timeout_while(guard, Duration::from_millis(250), |loads| *loads <= before)
                            .unwrap();
                        if *guard > before {
                            return Ok(());
                        }
                    }
                    let state = self.evaluate("(async () => document.readyState + ' ' + location.href)()")?;
                    if state.starts_with("complete ") && state.ends_with(url) {
                        return Ok(());
                    }
                    if start.elapsed() > Duration::from_secs(10) {
                        let more = self.evaluate("(async () => typeof window.model + typeof window.left + typeof window.right + \" \" + document.visibilityState + \" focus=\" + document.hasFocus() + \" \" + performance.getEntriesByType(\"resource\").map((r) => r.name.split(\"/\").pop() + \":\" + Math.round(r.responseEnd)).join(\",\"))()").unwrap_or_default();
                        return Err(format!("{url} did not finish loading ({state}) {more}"));
                    }
                }
            }
            Driver::Bidi { conn, context } => conn
                .call("browsingContext.navigate", json!({ "context": context, "url": url, "wait": "complete" }), None)
                .map(|_| ()),
        }
    }

    /// Evaluates an expression that yields a string (awaiting a promise) and returns it.
    pub fn evaluate(&self, expression: &str) -> Result<String, String> {
        match self {
            Driver::Cdp { conn, session, .. } => {
                let r = conn.call(
                    "Runtime.evaluate",
                    json!({ "expression": expression, "awaitPromise": true, "returnByValue": true, "userGesture": true }),
                    Some(session),
                )?;
                if let Some(details) = r.get("exceptionDetails") {
                    let text = details["exception"]["description"]
                        .as_str()
                        .or(details["text"].as_str())
                        .unwrap_or("exception");
                    return Err(text.to_string());
                }
                Ok(r["result"]["value"].as_str().unwrap_or("").to_string())
            }
            Driver::Bidi { conn, context } => {
                let r = conn.call(
                    "script.evaluate",
                    json!({
                        "expression": expression,
                        "target": { "context": context },
                        "awaitPromise": true,
                        "resultOwnership": "none",
                        "userActivation": true,
                    }),
                    None,
                )?;
                if r["type"] == "exception" {
                    let d = &r["exceptionDetails"];
                    return Err(d["text"].as_str().unwrap_or("exception").to_string());
                }
                Ok(r["result"]["value"].as_str().unwrap_or("").to_string())
            }
        }
    }

    /// A script that runs in every page before its own scripts.
    pub fn add_init_script(&self, source: &str) -> Result<(), String> {
        match self {
            Driver::Cdp { conn, session, .. } => conn
                .call("Page.addScriptToEvaluateOnNewDocument", json!({ "source": source }), Some(session))
                .map(|_| ()),
            Driver::Bidi { conn, .. } => conn
                .call(
                    "script.addPreloadScript",
                    json!({ "functionDeclaration": format!("() => {{ {source} }}") }),
                    None,
                )
                .map(|_| ()),
        }
    }

    pub fn keys(&self, actions: &[KeyAction]) -> Result<(), String> {
        match self {
            Driver::Cdp { conn, session, .. } => {
                for a in actions {
                    let mut p = json!({
                        "type": if !a.down { "keyUp" } else if a.key.text.is_empty() { "rawKeyDown" } else { "keyDown" },
                        "modifiers": a.modifiers,
                        "windowsVirtualKeyCode": a.key.key_code,
                        "code": a.key.code,
                        "key": a.key.key,
                        "location": a.key.location,
                        "isKeypad": false,
                    });
                    if a.down {
                        p["text"] = json!(a.key.text);
                        p["unmodifiedText"] = json!(a.key.text);
                        p["autoRepeat"] = json!(a.repeat);
                    }
                    conn.call("Input.dispatchKeyEvent", p, Some(session))?;
                }
                Ok(())
            }
            Driver::Bidi { conn, context } => {
                let list: Vec<Value> = actions
                    .iter()
                    .map(|a| json!({ "type": if a.down { "keyDown" } else { "keyUp" }, "value": a.key.webdriver }))
                    .collect();
                perform(conn, context, json!({ "type": "key", "id": "keyboard", "actions": list }))
            }
        }
    }

    /// Text that is not on the keyboard layout (accents, emoji, CJK).
    pub fn insert_text(&self, text: &str) -> Result<(), String> {
        match self {
            Driver::Cdp { conn, session, .. } => {
                conn.call("Input.insertText", json!({ "text": text }), Some(session)).map(|_| ())
            }
            Driver::Bidi { conn, context } => {
                let mut list = Vec::new();
                for ch in text.chars() {
                    list.push(json!({ "type": "keyDown", "value": ch.to_string() }));
                    list.push(json!({ "type": "keyUp", "value": ch.to_string() }));
                }
                perform(conn, context, json!({ "type": "key", "id": "keyboard", "actions": list }))
            }
        }
    }

    pub fn mouse(&self, actions: &[MouseAction]) -> Result<(), String> {
        match self {
            Driver::Cdp { conn, session, .. } => {
                for a in actions {
                    let p = json!({
                        "type": match a.kind { MouseKind::Move => "mouseMoved", MouseKind::Down => "mousePressed", MouseKind::Up => "mouseReleased" },
                        "x": a.x,
                        "y": a.y,
                        "modifiers": a.modifiers,
                        "button": a.button.map_or("none", Button::cdp),
                        "buttons": a.buttons,
                        "clickCount": if a.kind == MouseKind::Move { 0 } else { a.click_count },
                    });
                    conn.call("Input.dispatchMouseEvent", p, Some(session))?;
                }
                Ok(())
            }
            Driver::Bidi { conn, context } => {
                let list: Vec<Value> = actions
                    .iter()
                    .map(|a| match a.kind {
                        MouseKind::Move => json!({ "type": "pointerMove", "x": a.x, "y": a.y, "origin": "viewport" }),
                        MouseKind::Down => json!({ "type": "pointerDown", "button": a.button.map_or(0, Button::bidi) }),
                        MouseKind::Up => json!({ "type": "pointerUp", "button": a.button.map_or(0, Button::bidi) }),
                    })
                    .collect();
                perform(
                    conn,
                    context,
                    json!({ "type": "pointer", "id": "mouse", "parameters": { "pointerType": "mouse" }, "actions": list }),
                )
            }
        }
    }
}

fn perform(conn: &Conn, context: &str, source: Value) -> Result<(), String> {
    conn.call("input.performActions", json!({ "context": context, "actions": [source] }), None).map(|_| ())
}
