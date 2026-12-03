//! A small language server behind a WebSocket, for the browser LSP client's tests.
//!
//! It keeps each document's text from didOpen and incremental didChange, reports every
//! `TODO` as a warning, and answers hover, completion, definition, references and rename by
//! word. Positions count characters, which equals the UTF-16 units of the ASCII texts the
//! tests send.

use std::collections::HashMap;
use std::net::{TcpListener, TcpStream};
use std::thread;

use serde_json::{Value, json};
use tungstenite::Message;

pub struct LspServer {
    pub port: u16,
}

type Text = Vec<char>;

fn offset_of(text: &Text, line: usize, character: usize) -> usize {
    let mut i = 0;
    for _ in 0..line {
        match text[i..].iter().position(|&c| c == '\n') {
            Some(nl) => i += nl + 1,
            None => return text.len(),
        }
    }
    let end = text[i..].iter().position(|&c| c == '\n').map_or(text.len(), |n| i + n);
    (i + character).min(end)
}

fn position_of(text: &Text, offset: usize) -> Value {
    let before = &text[..offset.min(text.len())];
    let line = before.iter().filter(|&&c| c == '\n').count();
    let line_start = before.iter().rposition(|&c| c == '\n').map_or(0, |p| p + 1);
    json!({ "line": line, "character": before.len() - line_start })
}

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn word_at(text: &Text, offset: usize) -> Option<(String, usize, usize)> {
    let mut a = offset.min(text.len());
    let mut b = a;
    while a > 0 && is_word(text[a - 1]) {
        a -= 1;
    }
    while b < text.len() && is_word(text[b]) {
        b += 1;
    }
    (a < b).then(|| (text[a..b].iter().collect(), a, b))
}

/// Whole-word occurrences of `word`, as (start, end) offsets.
fn occurrences(text: &Text, word: &str) -> Vec<(usize, usize)> {
    let w: Vec<char> = word.chars().collect();
    let mut out = Vec::new();
    if w.is_empty() {
        return out;
    }
    let mut i = 0;
    while i + w.len() <= text.len() {
        let before_ok = i == 0 || !is_word(text[i - 1]);
        let after_ok = i + w.len() == text.len() || !is_word(text[i + w.len()]);
        if before_ok && after_ok && text[i..i + w.len()] == w[..] {
            out.push((i, i + w.len()));
            i += w.len();
        } else {
            i += 1;
        }
    }
    out
}

fn range(text: &Text, (start, end): (usize, usize)) -> Value {
    json!({ "start": position_of(text, start), "end": position_of(text, end) })
}

fn diagnose(uri: &str, text: &Text) -> Value {
    let diagnostics: Vec<Value> = occurrences(text, "TODO")
        .into_iter()
        .map(|o| json!({ "range": range(text, o), "severity": 2, "message": "Unresolved TODO" }))
        .collect();
    json!({ "jsonrpc": "2.0", "method": "textDocument/publishDiagnostics", "params": { "uri": uri, "diagnostics": diagnostics } })
}

fn position_param(p: &Value) -> (usize, usize) {
    (p["position"]["line"].as_u64().unwrap_or(0) as usize, p["position"]["character"].as_u64().unwrap_or(0) as usize)
}

/// The messages to send back for one request or notification.
fn handle(message: &Value, docs: &mut HashMap<String, Text>) -> Vec<Value> {
    let method = message["method"].as_str().unwrap_or("");
    let params = &message["params"];
    let id = message.get("id").cloned();
    let reply = |result: Value| vec![json!({ "jsonrpc": "2.0", "id": id, "result": result })];
    let uri = params["textDocument"]["uri"].as_str().unwrap_or("").to_string();
    let empty = Text::new();
    let doc = docs.get(&uri).unwrap_or(&empty);
    let at = {
        let (line, character) = position_param(params);
        if params.get("position").is_some() { offset_of(doc, line, character) } else { 0 }
    };
    match method {
        "initialize" => reply(json!({
            "capabilities": {
                "textDocumentSync": 2,
                "hoverProvider": true,
                "completionProvider": { "triggerCharacters": ["."] },
                "definitionProvider": true,
                "referencesProvider": true,
                "renameProvider": true,
            },
            "serverInfo": { "name": "test-lsp" },
        })),
        "textDocument/didOpen" => {
            let text: Text = params["textDocument"]["text"].as_str().unwrap_or("").chars().collect();
            let out = vec![diagnose(&uri, &text)];
            docs.insert(uri, text);
            out
        }
        "textDocument/didChange" => {
            let mut text = docs.get(&uri).cloned().unwrap_or_default();
            for change in params["contentChanges"].as_array().into_iter().flatten() {
                let new: Text = change["text"].as_str().unwrap_or("").chars().collect();
                if change.get("range").is_none() {
                    text = new;
                    continue;
                }
                let r = &change["range"];
                let from = offset_of(
                    &text,
                    r["start"]["line"].as_u64().unwrap_or(0) as usize,
                    r["start"]["character"].as_u64().unwrap_or(0) as usize,
                );
                let to = offset_of(
                    &text,
                    r["end"]["line"].as_u64().unwrap_or(0) as usize,
                    r["end"]["character"].as_u64().unwrap_or(0) as usize,
                );
                text.splice(from..to.max(from), new);
            }
            let out = vec![diagnose(&uri, &text)];
            docs.insert(uri, text);
            out
        }
        "textDocument/hover" => match word_at(doc, at) {
            Some((word, a, b)) => reply(json!({
                "contents": { "kind": "markdown", "value": format!("**{word}** has {} letters", word.chars().count()) },
                "range": range(doc, (a, b)),
            })),
            None => reply(Value::Null),
        },
        "textDocument/completion" => {
            // The words of the document, except the one being typed.
            let typing = word_at(doc, at).map(|w| w.0);
            let mut words: Vec<String> = Vec::new();
            let mut current = String::new();
            for &c in doc.iter().chain(std::iter::once(&' ')) {
                if is_word(c) {
                    current.push(c);
                } else if !current.is_empty() {
                    let w = std::mem::take(&mut current);
                    if !words.contains(&w) && Some(&w) != typing.as_ref() {
                        words.push(w);
                    }
                }
            }
            let mut items: Vec<Value> = words.into_iter().map(|w| json!({ "label": w, "kind": 6 })).collect();
            items.push(json!({
                "label": "serverItem", "kind": 3,
                "documentation": { "kind": "markdown", "value": "From the server." },
                "insertText": "serverItem($1)", "insertTextFormat": 2,
            }));
            reply(json!({ "isIncomplete": false, "items": items }))
        }
        "textDocument/definition" => {
            let first = word_at(doc, at).and_then(|(w, _, _)| occurrences(doc, &w).into_iter().next());
            reply(first.map_or(Value::Null, |f| json!({ "uri": uri, "range": range(doc, f) })))
        }
        "textDocument/references" => {
            let list: Vec<Value> = word_at(doc, at)
                .map(|(w, _, _)| {
                    occurrences(doc, &w).into_iter().map(|o| json!({ "uri": uri, "range": range(doc, o) })).collect()
                })
                .unwrap_or_default();
            reply(json!(list))
        }
        "textDocument/rename" => {
            let new_name = params["newName"].as_str().unwrap_or("");
            let edits: Vec<Value> = word_at(doc, at)
                .map(|(w, _, _)| {
                    occurrences(doc, &w)
                        .into_iter()
                        .map(|o| json!({ "range": range(doc, o), "newText": new_name }))
                        .collect()
                })
                .unwrap_or_default();
            reply(json!({ "changes": { uri.clone(): edits } }))
        }
        "shutdown" => reply(Value::Null),
        _ if id.is_some() => reply(Value::Null),
        _ => Vec::new(),
    }
}

fn serve(stream: TcpStream) {
    let Ok(mut socket) = tungstenite::accept(stream) else { return };
    let mut docs = HashMap::new();
    while let Ok(frame) = socket.read() {
        match frame {
            Message::Text(text) => {
                let Ok(message) = serde_json::from_str::<Value>(text.as_str()) else { continue };
                for out in handle(&message, &mut docs) {
                    if socket.send(Message::text(out.to_string())).is_err() {
                        return;
                    }
                }
            }
            Message::Close(_) => return,
            _ => {}
        }
    }
}

impl LspServer {
    /// Listens on a free port of 127.0.0.1; every connection gets its own documents.
    pub fn start() -> LspServer {
        let listener = TcpListener::bind("127.0.0.1:0").expect("lsp listener");
        let port = listener.local_addr().unwrap().port();
        // The thread ends with the test process; a listener has nothing to flush.
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                thread::spawn(move || serve(stream));
            }
        });
        LspServer { port }
    }
}
