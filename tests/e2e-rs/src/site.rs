//! A static file server for one test, replacing `serve.mjs`.
//!
//! Every test starts its own server on a free port. That also replaces Playwright's
//! `page.route`: a test tells the server to answer requests for some path with a 404 or to
//! hold them back, which behaves the same in both browsers and needs no request interception.
//!
//! One thread per connection, HTTP/1.1 keep-alive. Browsers open idle speculative
//! connections; a server that serves connections from a small thread pool (tiny_http) let
//! those starve real requests, and pages never finished loading.

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

#[derive(Clone)]
enum Rule {
    Fail,
    Delay(Duration),
}

#[derive(Default)]
struct State {
    rules: Vec<(String, Rule)>,
    /// Requests answered with 400 or more: status and path.
    failures: Vec<(u16, String)>,
}

pub struct Site {
    port: u16,
    state: Arc<Mutex<State>>,
    stop: Arc<AtomicBool>,
}

fn content_type(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()) {
        Some("html") => "text/html; charset=utf-8",
        Some("js" | "mjs") => "text/javascript; charset=utf-8",
        Some("wasm") => "application/wasm",
        Some("css") => "text/css",
        Some("json") => "application/json",
        Some("ico") => "image/x-icon",
        _ => "application/octet-stream",
    }
}

/// `%XX` escapes of a request path.
fn decode(path: &str) -> String {
    let bytes = path.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && let Some(hex) = path.get(i + 1..i + 3)
            && let Ok(v) = u8::from_str_radix(hex, 16)
        {
            out.push(v);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

impl Site {
    /// Serves `root` on a free port of 127.0.0.1.
    pub fn serve(root: impl Into<PathBuf>) -> Site {
        let root: PathBuf = root.into();
        let root = root.canonicalize().unwrap_or_else(|e| panic!("site root {}: {e}", root.display()));
        let listener = TcpListener::bind("127.0.0.1:0").expect("static server");
        let port = listener.local_addr().unwrap().port();
        let state: Arc<Mutex<State>> = Arc::default();
        let stop = Arc::new(AtomicBool::new(false));
        {
            let state = state.clone();
            let stop = stop.clone();
            thread::spawn(move || {
                for stream in listener.incoming() {
                    if stop.load(Ordering::Relaxed) {
                        break;
                    }
                    let Ok(stream) = stream else { continue };
                    stream.set_nodelay(true).ok();
                    let root = root.clone();
                    let state = state.clone();
                    thread::spawn(move || {
                        connection(stream, &root, &state);
                    });
                }
            });
        }
        Site { port, state, stop }
    }

    /// The editor's demo pages and modules: the repository's `web/` directory.
    pub fn web() -> Site {
        Site::serve(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web"))
    }

    pub fn origin(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    /// Requests whose path contains `part` get a 404 with an empty body.
    pub fn fail(&self, part: &str) {
        self.state.lock().unwrap().rules.push((part.to_string(), Rule::Fail));
    }

    /// Requests whose path contains `part` are answered after `ms` milliseconds.
    pub fn delay(&self, part: &str, ms: u64) {
        self.state.lock().unwrap().rules.push((part.to_string(), Rule::Delay(Duration::from_millis(ms))));
    }

    /// Requests that got a status of 400 or more, as "404 /path".
    pub fn failures(&self) -> Vec<String> {
        self.state.lock().unwrap().failures.iter().map(|(s, p)| format!("{s} {p}")).collect()
    }
}

impl Drop for Site {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        // Wakes the accept loop so that it sees the flag.
        TcpStream::connect(("127.0.0.1", self.port)).ok();
    }
}

/// Answers the requests of one connection until the client closes it.
fn connection(mut stream: TcpStream, root: &Path, state: &Mutex<State>) -> Option<()> {
    stream.set_read_timeout(Some(Duration::from_secs(120))).ok()?;
    let mut reader = BufReader::new(stream.try_clone().ok()?);
    loop {
        let mut request_line = String::new();
        if reader.read_line(&mut request_line).ok()? == 0 {
            return Some(());
        }
        // The headers: only `Connection: close` matters.
        let mut close = false;
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line).ok()? == 0 {
                return Some(());
            }
            if line == "\r\n" || line == "\n" {
                break;
            }
            if line.to_ascii_lowercase().starts_with("connection:") && line.to_ascii_lowercase().contains("close") {
                close = true;
            }
        }
        let mut parts = request_line.split_whitespace();
        let method = parts.next()?.to_string();
        let url = parts.next()?.to_string();
        respond(&mut stream, &method, &url, close, root, state)?;
        if close {
            return Some(());
        }
    }
}

fn respond(
    stream: &mut TcpStream,
    method: &str,
    url: &str,
    close: bool,
    root: &Path,
    state: &Mutex<State>,
) -> Option<()> {
    let path = decode(url.split(['?', '#']).next().unwrap_or("/"));
    let rules: Vec<Rule> = {
        let state = state.lock().unwrap();
        state.rules.iter().filter(|(part, _)| path.contains(part.as_str())).map(|(_, r)| r.clone()).collect()
    };
    for rule in &rules {
        if let Rule::Delay(d) = rule {
            thread::sleep(*d);
        }
    }
    let relative = path.trim_start_matches('/');
    let (status, kind, body) = if rules.iter().any(|r| matches!(r, Rule::Fail)) {
        (404, "text/plain", Vec::new())
    } else if relative.split(['/', '\\']).any(|part| part == "..") {
        (403, "text/plain", Vec::new())
    } else {
        let file = if relative.is_empty() || relative.ends_with('/') {
            root.join(relative).join("index.html")
        } else {
            root.join(relative)
        };
        match std::fs::read(&file) {
            Ok(body) => (200, content_type(&file), body),
            Err(_) => (404, "text/plain", Vec::new()),
        }
    };
    if status >= 400 {
        state.lock().unwrap().failures.push((status, path));
    }
    let reason = match status {
        200 => "OK",
        403 => "Forbidden",
        _ => "Not Found",
    };
    let connection = if close { "close" } else { "keep-alive" };
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: {connection}\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes()).ok()?;
    if method != "HEAD" {
        stream.write_all(&body).ok()?;
    }
    stream.flush().ok()
}
