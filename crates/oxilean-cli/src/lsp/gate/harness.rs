//! A scripted editor for the gate: runs the server loop on its own thread over two pipes, sends
//! LSP messages, and reads what the server writes (parsed with `serde_json`, an independent
//! JSON reader).

use crate::lsp::server::{read_lsp_message, run_server_with_io, ServerOptions};
use serde_json::{json, Value};
use std::io::{BufReader, PipeWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

/// How long the gate waits for an answer of the server (an elaboration of a fixture takes well
/// under a second; the margin is for a loaded machine).
pub const WAIT: Duration = Duration::from_secs(60);

/// The fixture directory of the step oracle.
pub fn fixtures_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../oxilean-elab/tests/fixtures/steps")
}

/// The source of fixture `name`.
pub fn fixture(name: &str) -> String {
    let path = fixtures_dir().join(format!("{name}.lean"));
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The URI the gate gives fixture `name`.
pub fn fixture_uri(name: &str) -> String {
    format!("file:///gate/{name}.lean")
}

/// A fresh, empty directory below the system temp dir, for one test's discovery records.
pub fn temp_dir(label: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.subsec_nanos());
    let dir = std::env::temp_dir().join(format!("oxl-{label}-{}-{nanos}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    // Private (0700): the server refuses a discovery directory other users can open.
    oxilean_infoview::transport::discovery::ensure_private_dir(&dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
    dir
}

/// The scripted editor.
pub struct Editor {
    input: Option<PipeWriter>,
    frames: Receiver<Value>,
    seen: Vec<Value>,
    scanned: usize,
    server: Option<JoinHandle<Result<(), String>>>,
    next_id: u64,
}

impl Editor {
    /// Starts the server loop with `options` and initializes it (`initialize` answered,
    /// `initialized` sent).
    pub fn start(options: ServerOptions) -> Editor {
        Editor::start_with_trace_fault(options, None)
    }

    /// The client capabilities the scripted editor declares by default: it can show
    /// documents (`window.showDocument.support`).
    pub fn default_capabilities() -> Value {
        json!({"window": {"showDocument": {"support": true}}})
    }

    /// [`Editor::start`] with other client capabilities.
    pub fn start_with_capabilities(options: ServerOptions, capabilities: Value) -> Editor {
        Editor::launch(options, None, capabilities, Value::Null)
    }

    /// [`Editor::start`] with other client capabilities and `workspaceFolders`.
    pub fn start_with_capabilities_and_root(
        options: ServerOptions,
        capabilities: Value,
        workspace_folders: Value,
    ) -> Editor {
        Editor::launch(options, None, capabilities, workspace_folders)
    }

    /// [`Editor::start`] with a planted fault of the traced tactics switched on for the server
    /// loop's thread (where the documents are elaborated).
    pub fn start_with_trace_fault(
        options: ServerOptions,
        trace_fault: Option<oxilean_elab::tactic::trace::TraceFault>,
    ) -> Editor {
        Editor::launch(
            options,
            trace_fault,
            Editor::default_capabilities(),
            Value::Null,
        )
    }

    fn launch(
        options: ServerOptions,
        trace_fault: Option<oxilean_elab::tactic::trace::TraceFault>,
        capabilities: Value,
        workspace_folders: Value,
    ) -> Editor {
        let (in_r, in_w) = std::io::pipe().unwrap_or_else(|e| panic!("pipe: {e}"));
        let (out_r, mut out_w) = std::io::pipe().unwrap_or_else(|e| panic!("pipe: {e}"));
        let server = thread::spawn(move || {
            let mut reader = BufReader::new(in_r);
            match trace_fault {
                Some(fault) => oxilean_elab::tactic::trace::with_fault(fault, || {
                    run_server_with_io(&mut reader, &mut out_w, &options)
                }),
                None => run_server_with_io(&mut reader, &mut out_w, &options),
            }
        });
        let (tx, frames) = mpsc::channel();
        thread::spawn(move || {
            let mut reader = BufReader::new(out_r);
            while let Ok(body) = read_lsp_message(&mut reader) {
                match serde_json::from_str::<Value>(&body) {
                    Ok(v) => {
                        if tx.send(v).is_err() {
                            return;
                        }
                    }
                    Err(e) => panic!("the server wrote invalid JSON ({e}): {body}"),
                }
            }
        });
        let mut editor = Editor {
            input: Some(in_w),
            frames,
            seen: Vec::new(),
            scanned: 0,
            server: Some(server),
            next_id: 0,
        };
        let id = editor.request(
            "initialize",
            json!({"processId": null, "rootUri": null, "capabilities": capabilities,
                   "workspaceFolders": workspace_folders,
                   "clientInfo": {"name": "gate-editor"}}),
        );
        assert!(editor.response(id).is_some(), "initialize was not answered");
        editor.notify("initialized", json!({}));
        editor
    }

    fn send(&mut self, message: Value) {
        let body = message.to_string();
        let frame = format!("Content-Length: {}\r\n\r\n{}", body.len(), body);
        let input = self
            .input
            .as_mut()
            .unwrap_or_else(|| panic!("input closed"));
        input
            .write_all(frame.as_bytes())
            .and_then(|_| input.flush())
            .unwrap_or_else(|e| panic!("write to the server: {e}"));
    }

    /// Sends a notification.
    pub fn notify(&mut self, method: &str, params: Value) {
        self.send(json!({"jsonrpc": "2.0", "method": method, "params": params}));
    }

    /// Answers a request of the server (`id` as the server sent it) with `result`.
    pub fn respond(&mut self, id: Value, result: Value) {
        self.send(json!({"jsonrpc": "2.0", "id": id, "result": result}));
    }

    /// Answers a request of the server with an error.
    pub fn respond_error(&mut self, id: Value, code: i64, message: &str) {
        self.send(json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}}));
    }

    /// Sends a request; returns its id.
    pub fn request(&mut self, method: &str, params: Value) -> u64 {
        self.next_id += 1;
        let id = self.next_id;
        self.send(json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        id
    }

    /// The first message from now on (messages already scanned are skipped) that satisfies
    /// `pred`, waiting at most `timeout`.
    pub fn wait_for(&mut self, timeout: Duration, pred: impl Fn(&Value) -> bool) -> Option<Value> {
        let deadline = Instant::now() + timeout;
        loop {
            while self.scanned < self.seen.len() {
                let i = self.scanned;
                self.scanned += 1;
                if pred(&self.seen[i]) {
                    return Some(self.seen[i].clone());
                }
            }
            let left = deadline.checked_duration_since(Instant::now())?;
            match self.frames.recv_timeout(left) {
                Ok(v) => self.seen.push(v),
                Err(RecvTimeoutError::Timeout) | Err(RecvTimeoutError::Disconnected) => {
                    return None
                }
            }
        }
    }

    /// The result of request `id` (searching every message, also those already scanned).
    pub fn response(&mut self, id: u64) -> Option<Value> {
        let found = self
            .seen
            .iter()
            .find(|m| m["id"] == json!(id) && m.get("method").is_none())
            .cloned();
        if let Some(m) = found {
            return Some(m["result"].clone());
        }
        let deadline = Instant::now() + WAIT;
        loop {
            let left = deadline.checked_duration_since(Instant::now())?;
            let v = self.frames.recv_timeout(left).ok()?;
            self.seen.push(v.clone());
            if v["id"] == json!(id) && v.get("method").is_none() {
                return Some(v["result"].clone());
            }
        }
    }

    /// Sends a request and waits for its result, which is not kept (for the gates that send
    /// tens of thousands of requests; other messages are kept for [`Editor::wait_for`]).
    pub fn call(&mut self, method: &str, params: Value) -> Option<Value> {
        let id = self.request(method, params);
        let deadline = Instant::now() + WAIT;
        loop {
            let left = deadline.checked_duration_since(Instant::now())?;
            let v = self.frames.recv_timeout(left).ok()?;
            if v["id"] == json!(id) && v.get("method").is_none() {
                return Some(v["result"].clone());
            }
            self.seen.push(v);
        }
    }

    /// The next `publishDiagnostics` for `uri`.
    pub fn next_diagnostics(&mut self, uri: &str) -> Option<Value> {
        self.wait_for(WAIT, |m| {
            m["method"] == "textDocument/publishDiagnostics" && m["params"]["uri"] == uri
        })
        .map(|m| m["params"].clone())
    }

    /// Opens `text` as `uri` (version 1).
    pub fn open(&mut self, uri: &str, text: &str) {
        self.notify(
            "textDocument/didOpen",
            json!({"textDocument": {"uri": uri, "languageId": "lean4", "version": 1, "text": text}}),
        );
    }

    /// Every message received so far.
    pub fn messages(&self) -> &[Value] {
        &self.seen
    }

    /// Shuts the server down (`shutdown`, `exit`, end of input) and returns its result.
    pub fn finish(mut self) -> Result<(), String> {
        let id = self.request("shutdown", Value::Null);
        let _ = self.response(id);
        self.notify("exit", Value::Null);
        self.input = None;
        match self.server.take() {
            Some(h) => h
                .join()
                .unwrap_or_else(|_| Err("the server thread panicked".to_string())),
            None => Ok(()),
        }
    }
}

impl Drop for Editor {
    fn drop(&mut self) {
        // Closing the input ends the server loop; the thread is not joined here.
        self.input = None;
    }
}

/// Waits until `dir` holds a discovery record (written when the server handled `initialize`).
pub fn wait_for_discovery(dir: &Path) -> bool {
    let deadline = Instant::now() + WAIT;
    while Instant::now() < deadline {
        let records = oxilean_infoview::transport::list_records(dir).unwrap_or_default();
        if !records.is_empty() {
            return true;
        }
        thread::sleep(Duration::from_millis(10));
    }
    false
}
