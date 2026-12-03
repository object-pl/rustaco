//! A static file server for one test, replacing `serve.mjs`.
//!
//! Every test starts its own server on a free port. That also replaces Playwright's
//! `page.route`: a test tells the server to answer requests for some path with a 404 or to
//! hold them back, which behaves the same in both browsers and needs no request interception.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use tiny_http::{Header, Response, Server, StatusCode};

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
    server: Arc<Server>,
    state: Arc<Mutex<State>>,
    port: u16,
}

fn content_type(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()) {
        Some("html") => "text/html",
        Some("js" | "mjs") => "text/javascript",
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
        let server = Arc::new(Server::http("127.0.0.1:0").expect("static server"));
        let port = server.server_addr().to_ip().expect("ip address").port();
        let state: Arc<Mutex<State>> = Arc::default();
        {
            let server = server.clone();
            let state = state.clone();
            thread::spawn(move || {
                for request in server.incoming_requests() {
                    let root = root.clone();
                    let state = state.clone();
                    thread::spawn(move || answer(request, &root, &state));
                }
            });
        }
        Site { server, state, port }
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
        self.server.unblock();
    }
}

fn answer(request: tiny_http::Request, root: &Path, state: &Mutex<State>) {
    let url = request.url().to_string();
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
    let reply = |request: tiny_http::Request, status: u16, body: Vec<u8>, kind: &'static str| {
        if status >= 400 {
            state.lock().unwrap().failures.push((status, path.clone()));
        }
        // Every response closes its connection: tiny_http serves keep-alive connections from a
        // small thread pool, which a browser's idle speculative connections can fill up.
        let headers = vec![Header::from_bytes("content-type", kind).unwrap(), Header::from_bytes("connection", "close").unwrap()];
        request.respond(Response::new(StatusCode(status), headers, body.as_slice(), Some(body.len()), None)).ok();
    };
    if rules.iter().any(|r| matches!(r, Rule::Fail)) {
        return reply(request, 404, Vec::new(), "text/plain");
    }
    let relative = path.trim_start_matches('/');
    if relative.split(['/', '\\']).any(|part| part == "..") {
        return reply(request, 403, Vec::new(), "text/plain");
    }
    let file = if relative.is_empty() || relative.ends_with('/') {
        root.join(relative).join("index.html")
    } else {
        root.join(relative)
    };
    match std::fs::read(&file) {
        Ok(body) => reply(request, 200, body, content_type(&file)),
        Err(_) => reply(request, 404, Vec::new(), "text/plain"),
    }
}
