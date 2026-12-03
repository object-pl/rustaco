//! One browser page, and the calls the tests make on it: navigation, scripts, keyboard,
//! mouse, locators. The calls are the same for Chromium and Firefox; `driver.rs` holds
//! the parts that differ.

use std::sync::{Arc, Mutex, OnceLock};
use std::thread::sleep;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::browser::{self, BrowserKind, Process};
use crate::driver::{Button, ConsoleMessage, Driver, KeyAction, MouseAction, MouseKind, Shared};
use crate::expect;
use crate::keys::{self, Modifier};
use crate::lsp::LspServer;
use crate::site::Site;

/// True where the tests use Command in place of Control.
pub const MAC: bool = cfg!(target_os = "macos");
/// The shortcut modifier of the platform, as the tests write it in key names.
pub const MOD: &str = if MAC { "Meta" } else { "Control" };

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Default)]
struct Input {
    modifiers: Vec<Modifier>,
    pressed: Vec<&'static str>,
    x: f64,
    y: f64,
    buttons: u32,
    held: Option<Button>,
}

impl Input {
    fn modifier_mask(&self) -> u32 {
        self.modifiers.iter().fold(0, |m, k| m | k.mask())
    }
}

pub struct Page {
    driver: Driver,
    shared: Arc<Shared>,
    pub kind: BrowserKind,
    site: Site,
    lsp: OnceLock<LspServer>,
    input: Mutex<Input>,
    // Last, so the browser is killed after everything that talks to it is gone.
    _process: Process,
}

fn short(text: &str) -> String {
    let flat: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() > 300 { format!("{}...", flat.chars().take(300).collect::<String>()) } else { flat }
}

impl Page {
    /// A new browser with one blank page, serving the editor's `web/` directory.
    pub fn launch(kind: BrowserKind) -> Page {
        Page::launch_on(kind, Site::web())
    }

    /// A new browser whose pages load from `site`.
    pub fn launch_on(kind: BrowserKind, site: Site) -> Page {
        let (process, driver, shared) = browser::launch(kind);
        Page {
            driver,
            shared,
            kind,
            site,
            lsp: OnceLock::new(),
            input: Mutex::new(Input::default()),
            _process: process,
        }
    }

    pub fn site(&self) -> &Site {
        &self.site
    }

    /// `ws://` address of this test's fake language server (`lsp.rs`), started on first use.
    pub fn lsp_url(&self) -> String {
        format!("ws://127.0.0.1:{}", self.lsp.get_or_init(LspServer::start).port)
    }

    /// Opens a path of the site ("/" or "/diff.html") or a full URL, and waits for the load event.
    pub fn goto(&self, path: &str) {
        let url = if path.starts_with("http") { path.to_string() } else { format!("{}{path}", self.site.origin()) };
        self.driver.navigate(&url).unwrap_or_else(|e| panic!("{e}"));
    }

    // ---- scripts ----

    /// Runs `function` (JavaScript source of a function) in the page and returns its result as
    /// JSON. A promise is awaited; `undefined` comes back as null and drops out of objects.
    pub fn eval(&self, function: &str) -> Value {
        self.try_eval(function, None).unwrap_or_else(|e| panic!("{e}\n  in: {}", short(function)))
    }

    /// Like `eval`, with one JSON argument passed to the function.
    pub fn eval_with(&self, function: &str, arg: Value) -> Value {
        self.try_eval(function, Some(arg)).unwrap_or_else(|e| panic!("{e}\n  in: {}", short(function)))
    }

    pub fn try_eval(&self, function: &str, arg: Option<Value>) -> Result<Value, String> {
        let call = match arg {
            Some(a) => format!("({function})({a})"),
            None => format!("({function})()"),
        };
        let expression =
            format!("(async () => {{ const r = await {call}; return r === undefined ? '' : JSON.stringify(r); }})()");
        let text = self.driver.evaluate(&expression)?;
        if text.is_empty() {
            Ok(Value::Null)
        } else {
            serde_json::from_str(&text).map_err(|e| format!("result is not JSON: {e}"))
        }
    }

    /// Waits until `function` returns something truthy.
    pub fn wait_for_function(&self, function: &str) {
        self.wait_for_function_with(function, Value::Null);
    }

    pub fn wait_for_function_with(&self, function: &str, arg: Value) {
        let wrapped = format!("async (a) => !!(await ({function})(a))");
        let start = Instant::now();
        loop {
            if self.eval_with(&wrapped, arg.clone()) == json!(true) {
                return;
            }
            assert!(start.elapsed() < Duration::from_secs(30), "waiting for {} timed out", short(function));
            sleep(Duration::from_millis(30));
        }
    }

    pub fn wait_for_timeout(&self, ms: u64) {
        sleep(Duration::from_millis(ms));
    }

    /// A script that runs in every page of this browser before the page's own scripts.
    pub fn add_init_script(&self, function: &str) {
        self.driver.add_init_script(&format!("({function})()")).unwrap_or_else(|e| panic!("{e}"));
    }

    // ---- what the page reported ----

    /// Console messages so far.
    pub fn console(&self) -> Vec<ConsoleMessage> {
        self.shared.console.lock().unwrap().clone()
    }

    /// Texts of console errors and uncaught exceptions so far.
    pub fn errors(&self) -> Vec<String> {
        let mut out: Vec<String> = self.shared.errors.lock().unwrap().clone();
        out.extend(self.console().into_iter().filter(|m| m.kind == "error").map(|m| m.text));
        out
    }

    /// Texts of console warnings so far.
    pub fn warnings(&self) -> Vec<String> {
        self.console().into_iter().filter(|m| m.kind == "warning").map(|m| m.text).collect()
    }

    // ---- keyboard ----

    /// Presses a key or a combination: "Enter", "Control+Shift+z", "Alt+ArrowDown".
    pub fn press(&self, combo: &str) {
        let mut parts = keys::split(combo);
        let last = parts.pop().expect("a key");
        for m in &parts {
            self.key_down(m);
        }
        self.key_down(last);
        self.key_up(last);
        for m in parts.iter().rev() {
            self.key_up(m);
        }
    }

    pub fn key_down(&self, name: &str) {
        let mut input = self.input.lock().unwrap();
        let mut key = keys::lookup(name).unwrap_or_else(|| panic!("unknown key {name:?}"));
        if input.modifiers.contains(&Modifier::Shift) {
            key = keys::shifted(&key);
        }
        if let Some(m) = Modifier::parse(&key.key)
            && !input.modifiers.contains(&m)
        {
            input.modifiers.push(m);
        }
        // A key held with Control, Alt or Meta types nothing.
        if input.modifiers.iter().any(|m| *m != Modifier::Shift) {
            key.text.clear();
        }
        let repeat = input.pressed.contains(&key.code);
        if !repeat {
            input.pressed.push(key.code);
        }
        let action = KeyAction { down: true, modifiers: input.modifier_mask(), key, repeat };
        self.driver.keys(&[action]).unwrap_or_else(|e| panic!("{e}"));
    }

    pub fn key_up(&self, name: &str) {
        let mut input = self.input.lock().unwrap();
        let mut key = keys::lookup(name).unwrap_or_else(|| panic!("unknown key {name:?}"));
        if input.modifiers.contains(&Modifier::Shift) {
            key = keys::shifted(&key);
        }
        if let Some(m) = Modifier::parse(&key.key) {
            input.modifiers.retain(|k| *k != m);
        }
        input.pressed.retain(|c| *c != key.code);
        let action = KeyAction { down: false, modifiers: input.modifier_mask(), key, repeat: false };
        self.driver.keys(&[action]).unwrap_or_else(|e| panic!("{e}"));
    }

    /// Types text one character at a time. Characters on the keyboard layout are pressed as
    /// keys; the others (accents, emoji, CJK) are inserted as text.
    pub fn type_text(&self, text: &str) {
        for ch in text.chars() {
            let name = ch.to_string();
            if keys::lookup(&name).is_some() {
                self.press(&name);
            } else {
                self.driver.insert_text(&name).unwrap_or_else(|e| panic!("{e}"));
            }
        }
    }

    // ---- mouse ----

    fn mouse_action(&self, kind: MouseKind, button: Option<Button>, click_count: u32) -> MouseAction {
        let mut input = self.input.lock().unwrap();
        match (kind, button) {
            (MouseKind::Down, Some(b)) => {
                input.buttons |= b.mask();
                input.held = Some(b);
            }
            (MouseKind::Up, Some(b)) => {
                input.buttons &= !b.mask();
                input.held = None;
            }
            _ => {}
        }
        MouseAction {
            kind,
            x: input.x,
            y: input.y,
            button: if kind == MouseKind::Move { input.held } else { button },
            buttons: input.buttons,
            click_count,
            modifiers: input.modifier_mask(),
        }
    }

    /// Moves the pointer to viewport coordinates.
    pub fn mouse_move(&self, x: f64, y: f64) {
        self.mouse_move_steps(x, y, 1);
    }

    /// Moves the pointer in `steps` equal steps, so a drag passes through the points between.
    pub fn mouse_move_steps(&self, x: f64, y: f64, steps: u32) {
        let (x0, y0) = {
            let input = self.input.lock().unwrap();
            (input.x, input.y)
        };
        let mut actions = Vec::new();
        for i in 1..=steps {
            let t = f64::from(i) / f64::from(steps);
            {
                let mut input = self.input.lock().unwrap();
                input.x = x0 + (x - x0) * t;
                input.y = y0 + (y - y0) * t;
            }
            actions.push(self.mouse_action(MouseKind::Move, None, 0));
        }
        self.driver.mouse(&actions).unwrap_or_else(|e| panic!("{e}"));
    }

    pub fn mouse_down(&self) {
        let a = self.mouse_action(MouseKind::Down, Some(Button::Left), 1);
        self.driver.mouse(&[a]).unwrap_or_else(|e| panic!("{e}"));
    }

    pub fn mouse_up(&self) {
        let a = self.mouse_action(MouseKind::Up, Some(Button::Left), 1);
        self.driver.mouse(&[a]).unwrap_or_else(|e| panic!("{e}"));
    }

    fn click_at(&self, x: f64, y: f64, button: Button, count: u32) {
        self.mouse_move(x, y);
        let mut actions = Vec::new();
        for n in 1..=count {
            actions.push(self.mouse_action(MouseKind::Down, Some(button), n));
            actions.push(self.mouse_action(MouseKind::Up, Some(button), n));
        }
        self.driver.mouse(&actions).unwrap_or_else(|e| panic!("{e}"));
    }

    pub fn mouse_click(&self, x: f64, y: f64) {
        self.click_at(x, y, Button::Left, 1);
    }

    pub fn mouse_right_click(&self, x: f64, y: f64) {
        self.click_at(x, y, Button::Right, 1);
    }

    // ---- locators ----

    /// Elements matching a CSS selector, looking inside open shadow roots too.
    pub fn locator(&self, selector: &str) -> Locator<'_> {
        Locator { page: self, chain: vec![(selector.to_string(), None)] }
    }
}

/// Finds elements by a chain of CSS selectors, each searched inside the matches of the one
/// before (and inside their shadow roots), and runs a snippet on the result.
const PRELUDE: &str = r#"
const deepAll = (root, sel) => {
  const out = [];
  const seen = new Set();
  const visit = (scope) => {
    for (const el of scope.querySelectorAll(sel)) if (!seen.has(el)) { seen.add(el); out.push(el); }
    if (scope.shadowRoot) visit(scope.shadowRoot);
    for (const host of scope.querySelectorAll('*')) if (host.shadowRoot) visit(host.shadowRoot);
  };
  visit(root);
  return out;
};
const resolve = (chain) => {
  let scopes = [document];
  for (const step of chain) {
    let found = [];
    for (const s of scopes) for (const el of deepAll(s, step.sel)) if (!found.includes(el)) found.push(el);
    if (step.nth !== null) found = found[step.nth] ? [found[step.nth]] : [];
    scopes = found;
  }
  return scopes;
};
const visible = (e) => {
  const r = e.getBoundingClientRect();
  return r.width > 0 && r.height > 0 && getComputedStyle(e).visibility !== 'hidden';
};
const norm = (s) => (s ?? '').replace(/\s+/g, ' ').trim();
"#;

#[derive(Default, Clone, Copy)]
pub struct Click<'a> {
    /// Offset from the element's top-left corner; the centre when `None`.
    pub position: Option<(f64, f64)>,
    pub modifiers: &'a [&'a str],
    pub button: Option<Button>,
}

pub struct Locator<'a> {
    page: &'a Page,
    chain: Vec<(String, Option<usize>)>,
}

impl<'a> Locator<'a> {
    /// Elements matching `selector` inside this locator's elements.
    pub fn locator(&self, selector: &str) -> Locator<'a> {
        let mut chain = self.chain.clone();
        chain.push((selector.to_string(), None));
        Locator { page: self.page, chain }
    }

    pub fn first(&self) -> Locator<'a> {
        self.nth(0)
    }

    pub fn nth(&self, n: usize) -> Locator<'a> {
        let mut chain = self.chain.clone();
        chain.last_mut().expect("a selector").1 = Some(n);
        Locator { page: self.page, chain }
    }

    /// Runs `body` with `els` (the matches) and `el` (the first) in scope and returns what it returns.
    fn run(&self, body: &str) -> Value {
        let chain: Vec<Value> = self.chain.iter().map(|(sel, nth)| json!({ "sel": sel, "nth": nth })).collect();
        let function = format!("(chain) => {{ {PRELUDE} const els = resolve(chain); const el = els[0]; {body} }}");
        self.page.eval_with(&function, Value::Array(chain))
    }

    pub fn count(&self) -> usize {
        self.run("return els.length;").as_u64().unwrap_or(0) as usize
    }

    pub fn is_visible(&self) -> bool {
        self.run("return !!el && visible(el);") == json!(true)
    }

    /// The first match's text content, whitespace collapsed.
    pub fn text(&self) -> String {
        self.run("return el ? norm(el.textContent) : null;").as_str().unwrap_or("").to_string()
    }

    pub fn texts(&self) -> Vec<String> {
        self.run("return els.map((e) => norm(e.textContent));")
            .as_array()
            .map(|a| a.iter().map(|v| v.as_str().unwrap_or("").to_string()).collect())
            .unwrap_or_default()
    }

    /// The first match's rendered text, with line breaks.
    pub fn inner_text(&self) -> String {
        self.wait_visible();
        self.run("return el.innerText;").as_str().unwrap_or("").to_string()
    }

    pub fn value(&self) -> String {
        self.run("return el ? el.value : null;").as_str().unwrap_or("").to_string()
    }

    fn wait_visible(&self) {
        let start = Instant::now();
        while !self.is_visible() {
            assert!(start.elapsed() < Duration::from_secs(30), "{:?} did not become visible", self.chain);
            sleep(Duration::from_millis(30));
        }
    }

    /// Position and size in viewport coordinates.
    pub fn bounding_box(&self) -> Rect {
        self.wait_visible();
        let v = self
            .run("const r = el.getBoundingClientRect(); return { x: r.x, y: r.y, width: r.width, height: r.height };");
        Rect {
            x: v["x"].as_f64().unwrap(),
            y: v["y"].as_f64().unwrap(),
            width: v["width"].as_f64().unwrap(),
            height: v["height"].as_f64().unwrap(),
        }
    }

    pub fn click(&self) {
        self.click_with(Click::default());
    }

    /// Clicks at `position`, an offset from the element's top-left corner.
    pub fn click_at(&self, x: f64, y: f64) {
        self.click_with(Click { position: Some((x, y)), ..Click::default() });
    }

    pub fn dblclick_at(&self, x: f64, y: f64) {
        self.click_n(Click { position: Some((x, y)), ..Click::default() }, 2);
    }

    pub fn click_with(&self, options: Click) {
        self.click_n(options, 1);
    }

    fn click_n(&self, options: Click, count: u32) {
        self.wait_visible();
        // A target outside the viewport is scrolled in first.
        self.run("const r = el.getBoundingClientRect(); if (r.bottom < 0 || r.top > innerHeight || r.right < 0 || r.left > innerWidth) el.scrollIntoView({ block: 'center', inline: 'center' });");
        let b = self.bounding_box();
        let (dx, dy) = options.position.unwrap_or((b.width / 2.0, b.height / 2.0));
        for m in options.modifiers {
            self.page.key_down(m);
        }
        let button = options.button.unwrap_or(Button::Left);
        self.page.click_at(b.x + dx, b.y + dy, button, count);
        for m in options.modifiers.iter().rev() {
            self.page.key_up(m);
        }
    }

    /// Replaces the value of an input and fires its `input` event.
    pub fn fill(&self, text: &str) {
        self.wait_visible();
        let chain: Vec<Value> = self.chain.iter().map(|(sel, nth)| json!({ "sel": sel, "nth": nth })).collect();
        let function = format!(
            "([chain, text]) => {{ {PRELUDE} const el = resolve(chain)[0]; el.focus(); el.select?.(); \
             const set = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(el), 'value')?.set; \
             if (set) set.call(el, text); else el.value = text; \
             el.dispatchEvent(new InputEvent('input', {{ bubbles: true, inputType: 'insertText', data: text }})); }}"
        );
        self.page.eval_with(&function, json!([chain, text]));
    }

    /// Focuses the element, then presses a key.
    pub fn press(&self, combo: &str) {
        self.run("el.focus();");
        self.page.press(combo);
    }

    /// Dispatches a bubbling mouse event of this type (for example "mousedown") at the element.
    pub fn dispatch_event(&self, event: &str) {
        self.wait_visible();
        let chain: Vec<Value> = self.chain.iter().map(|(sel, nth)| json!({ "sel": sel, "nth": nth })).collect();
        let function = format!(
            "([chain, type]) => {{ {PRELUDE} resolve(chain)[0].dispatchEvent(new MouseEvent(type, {{ bubbles: true, cancelable: true, composed: true }})); }}"
        );
        self.page.eval_with(&function, json!([chain, event]));
    }

    // ---- retrying assertions ----

    pub fn expect_visible(&self) {
        expect::poll(&format!("{:?} visible", self.chain), || self.is_visible(), |v| *v);
    }

    pub fn expect_hidden(&self) {
        expect::poll(&format!("{:?} hidden", self.chain), || self.is_visible(), |v| !*v);
    }

    /// The text content equals `expected`, whitespace collapsed.
    pub fn expect_text(&self, expected: &str) {
        let want = expected.split_whitespace().collect::<Vec<_>>().join(" ");
        expect::poll(&format!("{:?} text", self.chain), || self.text(), |t| *t == want);
    }

    /// The text content of every match equals the list.
    pub fn expect_texts(&self, expected: &[&str]) {
        let want: Vec<String> = expected.iter().map(|s| s.to_string()).collect();
        expect::poll(&format!("{:?} texts", self.chain), || self.texts(), |t| *t == want);
    }

    pub fn expect_contains(&self, part: &str) {
        expect::poll(&format!("{:?} contains {part:?}", self.chain), || self.text(), |t| t.contains(part));
    }

    pub fn expect_not_contains(&self, part: &str) {
        expect::poll(&format!("{:?} without {part:?}", self.chain), || self.text(), |t| !t.contains(part));
    }

    pub fn expect_count(&self, n: usize) {
        expect::poll(&format!("{:?} count", self.chain), || self.count(), |c| *c == n);
    }

    pub fn expect_value(&self, expected: &str) {
        expect::poll(&format!("{:?} value", self.chain), || self.value(), |v| v == expected);
    }
}
