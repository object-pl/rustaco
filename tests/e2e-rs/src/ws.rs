//! A JSON-over-WebSocket connection shared by both browser protocols.
//!
//! Chromium's DevTools protocol and WebDriver BiDi use the same envelope: a request carries
//! an `id`, its response carries the same `id` plus either `result` or `error`, and a message
//! without an `id` is an event. A reader thread routes responses to their callers and hands
//! every event to a callback.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tungstenite::protocol::Role;
use tungstenite::{Message, WebSocket};

type Pending = Arc<Mutex<HashMap<u64, Sender<Result<Value, String>>>>>;

/// How long a protocol call may take before the test fails.
const CALL_TIMEOUT: Duration = Duration::from_secs(90);

pub struct Conn {
    writer: Mutex<WebSocket<TcpStream>>,
    next: AtomicU64,
    pending: Pending,
}

impl Conn {
    /// Connects to `ws://addr/path`, retrying while the browser is still starting.
    /// `on_event` runs on the reader thread: it must not call back into the connection.
    pub fn connect(addr: &str, path: &str, on_event: impl Fn(Value) + Send + 'static) -> Result<Arc<Conn>, String> {
        let deadline = Instant::now() + Duration::from_secs(30);
        let mut stream = loop {
            match TcpStream::connect(addr) {
                Ok(s) => break s,
                Err(e) if Instant::now() > deadline => return Err(format!("cannot connect to {addr}: {e}")),
                Err(_) => thread::sleep(Duration::from_millis(50)),
            }
        };
        stream.set_nodelay(true).ok();
        handshake(&mut stream, addr, path)?;
        let read_half = stream.try_clone().map_err(|e| e.to_string())?;
        let mut reader = WebSocket::from_raw_socket(read_half, Role::Client, None);
        let writer = WebSocket::from_raw_socket(stream, Role::Client, None);
        let pending: Pending = Arc::default();
        let routed = pending.clone();
        thread::spawn(move || {
            loop {
                let text = match reader.read() {
                    Ok(Message::Text(t)) => t,
                    Ok(Message::Close(_)) | Err(_) => break,
                    Ok(_) => continue,
                };
                let Ok(message) = serde_json::from_str::<Value>(text.as_str()) else { continue };
                match message.get("id").and_then(Value::as_u64) {
                    Some(id) => {
                        let answer = match message.get("error") {
                            Some(error) => Err(format!("{error} {}", message.get("message").unwrap_or(&Value::Null))),
                            None => Ok(message.get("result").cloned().unwrap_or(Value::Null)),
                        };
                        if let Some(tx) = routed.lock().unwrap().remove(&id) {
                            tx.send(answer).ok();
                        }
                    }
                    None => on_event(message),
                }
            }
            // The browser is gone: callers still waiting for an answer fail instead of hanging.
            for (_, tx) in routed.lock().unwrap().drain() {
                tx.send(Err("the browser closed the connection".into())).ok();
            }
        });
        Ok(Arc::new(Conn { writer: Mutex::new(writer), next: AtomicU64::new(1), pending }))
    }

    /// Sends one command and waits for its answer. `session` is the DevTools `sessionId` of a
    /// target; BiDi passes `None`.
    pub fn call(&self, method: &str, params: Value, session: Option<&str>) -> Result<Value, String> {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let mut message = json!({ "id": id, "method": method, "params": params });
        if let Some(s) = session {
            message["sessionId"] = json!(s);
        }
        let (tx, rx) = mpsc::channel();
        self.pending.lock().unwrap().insert(id, tx);
        {
            let mut writer = self.writer.lock().unwrap();
            writer.send(Message::text(message.to_string())).map_err(|e| format!("{method}: {e}"))?;
        }
        match rx.recv_timeout(CALL_TIMEOUT) {
            Ok(answer) => answer.map_err(|e| format!("{method}: {e}")),
            Err(_) => Err(format!("{method}: no answer within {} s", CALL_TIMEOUT.as_secs())),
        }
    }
}

/// The HTTP upgrade request. Read byte by byte so no frame bytes after the headers are lost.
fn handshake(stream: &mut TcpStream, addr: &str, path: &str) -> Result<(), String> {
    let request = format!(
        "GET {path} HTTP/1.1\r\nHost: {addr}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
         Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n"
    );
    stream.write_all(request.as_bytes()).map_err(|e| e.to_string())?;
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        stream.read_exact(&mut byte).map_err(|e| format!("handshake: {e}"))?;
        head.push(byte[0]);
        if head.len() > 16 * 1024 {
            return Err("handshake: response too long".into());
        }
    }
    let head = String::from_utf8_lossy(&head);
    if head.starts_with("HTTP/1.1 101") {
        Ok(())
    } else {
        Err(format!("handshake refused: {}", head.lines().next().unwrap_or("")))
    }
}
