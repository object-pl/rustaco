//! Starting a headless browser with a fresh profile and connecting to it.
//!
//! Chromium is driven over the DevTools protocol, Firefox over WebDriver BiDi, both on the
//! WebSocket the browser itself opens. No driver executable (chromedriver, geckodriver) and
//! no Node is involved.

use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::json;

use crate::driver::{Driver, Shared};
use crate::ws::Conn;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BrowserKind {
    Chromium,
    Firefox,
}

impl BrowserKind {
    pub fn name(self) -> &'static str {
        match self {
            BrowserKind::Chromium => "chromium",
            BrowserKind::Firefox => "firefox",
        }
    }
}

/// The viewport of Playwright's "Desktop Chrome" and "Desktop Firefox", which the tests were
/// written against.
pub const VIEWPORT: (u32, u32) = (1280, 720);

/// A running browser. Dropping it kills the process and deletes the profile.
pub struct Process {
    child: Child,
    dir: PathBuf,
}

impl Drop for Process {
    fn drop(&mut self) {
        self.child.kill().ok();
        self.child.wait().ok();
        fs::remove_dir_all(&self.dir).ok();
    }
}

fn crate_dir() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn on_path(names: &[&str]) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).flat_map(|d| names.iter().map(move |n| d.join(n))).find(|p| p.is_file())
}

/// The browser executable: `RUSTACO_CHROMIUM` / `RUSTACO_FIREFOX`, else the copy that
/// `scripts/e2e-browsers.sh` downloads, else one on the PATH.
pub fn executable(kind: BrowserKind) -> PathBuf {
    let (var, local, names): (&str, &str, &[&str]) = match kind {
        BrowserKind::Chromium => (
            "RUSTACO_CHROMIUM",
            "chrome/chrome",
            &["chrome", "google-chrome", "google-chrome-stable", "chromium", "chromium-browser"],
        ),
        BrowserKind::Firefox => ("RUSTACO_FIREFOX", "firefox/firefox", &["firefox"]),
    };
    if let Some(p) = std::env::var_os(var) {
        return PathBuf::from(p);
    }
    let downloaded = crate_dir().join("../../target/e2e-browsers").join(local);
    if downloaded.is_file() {
        return downloaded;
    }
    on_path(names).unwrap_or_else(|| {
        panic!("no {} found: run scripts/e2e-browsers.sh, or set {var} to the executable", kind.name())
    })
}

fn fresh_dir(kind: BrowserKind) -> PathBuf {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let dir = crate_dir().join("target/profiles").join(format!("{}-{}-{}", kind.name(), std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed)));
    fs::create_dir_all(&dir).expect("profile directory");
    dir
}

fn no_sandbox() -> bool {
    std::env::var_os("RUSTACO_E2E_NO_SANDBOX").is_some()
}

/// Starts the browser and opens one blank page of the standard viewport.
pub fn launch(kind: BrowserKind) -> (Process, Driver, Arc<Shared>) {
    match kind {
        BrowserKind::Chromium => launch_chromium(),
        BrowserKind::Firefox => launch_firefox(),
    }
}

fn launch_chromium() -> (Process, Driver, Arc<Shared>) {
    let dir = fresh_dir(BrowserKind::Chromium);
    let mut command = Command::new(executable(BrowserKind::Chromium));
    command
        .args([
            "--headless=new",
            "--remote-debugging-port=0",
            "--no-first-run",
            "--no-default-browser-check",
            "--disable-background-networking",
            "--disable-background-timer-throttling",
            "--disable-backgrounding-occluded-windows",
            "--disable-renderer-backgrounding",
            "--disable-component-update",
            "--disable-default-apps",
            "--disable-extensions",
            "--disable-sync",
            "--disable-breakpad",
            "--disable-features=Translate,MediaRouter,OptimizationHints",
            "--force-color-profile=srgb",
            "--hide-scrollbars",
            "--mute-audio",
            "--password-store=basic",
            "--use-mock-keychain",
            // Software WebGL, so the WebGL text layer works without a GPU.
            "--use-angle=swiftshader",
            "--enable-unsafe-swiftshader",
            "--ignore-gpu-blocklist",
        ])
        .arg(format!("--user-data-dir={}", dir.display()))
        .arg("about:blank")
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if no_sandbox() {
        command.arg("--no-sandbox");
    }
    let child = command.spawn().unwrap_or_else(|e| panic!("cannot start Chromium: {e}"));
    let process = Process { child, dir: dir.clone() };

    // Chromium writes its port and the browser WebSocket path into the profile.
    let file = dir.join("DevToolsActivePort");
    let deadline = Instant::now() + Duration::from_secs(30);
    let (port, path) = loop {
        if let Ok(text) = fs::read_to_string(&file) {
            let mut lines = text.lines();
            if let (Some(port), Some(path)) = (lines.next(), lines.next()) {
                break (port.trim().to_string(), path.trim().to_string());
            }
        }
        assert!(Instant::now() < deadline, "Chromium did not report its DevTools port");
        thread::sleep(Duration::from_millis(50));
    };

    let shared = Arc::new(Shared::default());
    let events = shared.clone();
    let conn = Conn::connect(&format!("127.0.0.1:{port}"), &path, move |e| events.on_cdp_event(&e)).expect("DevTools connection");
    let target = conn.call("Target.createTarget", json!({ "url": "about:blank" }), None).expect("create page");
    let attached = conn
        .call("Target.attachToTarget", json!({ "targetId": target["targetId"], "flatten": true }), None)
        .expect("attach to page");
    let session = attached["sessionId"].as_str().expect("session id").to_string();
    let s = Some(session.as_str());
    for domain in ["Page.enable", "Runtime.enable", "Log.enable"] {
        conn.call(domain, json!({}), s).unwrap_or_else(|e| panic!("{e}"));
    }
    conn.call(
        "Emulation.setDeviceMetricsOverride",
        json!({ "width": VIEWPORT.0, "height": VIEWPORT.1, "deviceScaleFactor": 1, "mobile": false }),
        s,
    )
    .expect("viewport");
    // A page that is not in the foreground still believes it has focus.
    conn.call("Emulation.setFocusEmulationEnabled", json!({ "enabled": true }), s).expect("focus emulation");
    (process, Driver::Cdp { conn, session, shared: shared.clone() }, shared)
}

const FIREFOX_PREFS: &str = r#"
user_pref("browser.shell.checkDefaultBrowser", false);
user_pref("browser.startup.homepage_override.mstone", "ignore");
user_pref("browser.startup.page", 0);
user_pref("browser.tabs.warnOnClose", false);
user_pref("browser.sessionstore.resume_from_crash", false);
user_pref("browser.aboutwelcome.enabled", false);
user_pref("browser.newtabpage.enabled", false);
user_pref("datareporting.policy.dataSubmissionEnabled", false);
user_pref("datareporting.healthreport.uploadEnabled", false);
user_pref("toolkit.telemetry.reportingpolicy.firstRun", false);
user_pref("app.update.enabled", false);
user_pref("app.update.auto", false);
user_pref("extensions.autoDisableScopes", 0);
user_pref("network.captive-portal-service.enabled", false);
user_pref("network.connectivity-service.enabled", false);
user_pref("services.settings.server", "");
user_pref("browser.safebrowsing.malware.enabled", false);
user_pref("browser.safebrowsing.phishing.enabled", false);
user_pref("browser.search.update", false);
user_pref("media.gmp-manager.url", "");
user_pref("dom.disable_open_during_load", false);
user_pref("focusmanager.testmode", true);
// Software WebGL, so the WebGL text layer works without a GPU.
user_pref("webgl.force-enabled", true);
user_pref("webgl.forbid-software", false);
user_pref("webgl.enable-webgl2", true);
"#;

fn launch_firefox() -> (Process, Driver, Arc<Shared>) {
    let dir = fresh_dir(BrowserKind::Firefox);
    fs::write(dir.join("user.js"), FIREFOX_PREFS).expect("Firefox preferences");
    let mut child = Command::new(executable(BrowserKind::Firefox))
        .args(["-headless", "-no-remote", "-profile"])
        .arg(&dir)
        .arg("--remote-debugging-port=0")
        .arg("about:blank")
        .env("MOZ_HEADLESS", "1")
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap_or_else(|e| panic!("cannot start Firefox: {e}"));
    let stderr = child.stderr.take().expect("Firefox stderr");
    let process = Process { child, dir };

    // Firefox announces the BiDi endpoint on stderr; the pipe is drained until it closes.
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            if let Some(at) = line.find("WebDriver BiDi listening on ws://") {
                tx.send(line[at + "WebDriver BiDi listening on ws://".len()..].trim().to_string()).ok();
            }
        }
    });
    let address = rx.recv_timeout(Duration::from_secs(60)).expect("Firefox did not announce its WebDriver BiDi port");

    let shared = Arc::new(Shared::default());
    let events = shared.clone();
    let conn = Conn::connect(&address, "/session", move |e| events.on_bidi_event(&e)).expect("BiDi connection");
    conn.call("session.new", json!({ "capabilities": {} }), None).expect("BiDi session");
    conn.call("session.subscribe", json!({ "events": ["log.entryAdded"] }), None).expect("subscribe to log");
    let tree = conn.call("browsingContext.getTree", json!({}), None).expect("browsing contexts");
    let context = tree["contexts"][0]["context"].as_str().expect("browsing context").to_string();
    conn.call(
        "browsingContext.setViewport",
        json!({ "context": context, "viewport": { "width": VIEWPORT.0, "height": VIEWPORT.1 }, "devicePixelRatio": 1 }),
        None,
    )
    .expect("viewport");
    (process, Driver::Bidi { conn, context }, shared)
}
