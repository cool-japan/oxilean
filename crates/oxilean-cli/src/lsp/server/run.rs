//! The server loop: one thread owns the session (documents, elaborations, the side channel's
//! state) and handles events from one channel, in order:
//!
//! - LSP messages, read by a reader thread from the editor (stdin, or any reader in tests);
//! - the side channel's client messages (`navigate`, `set_cursor`), forwarded by a small
//!   thread from the hub.
//!
//! So neither the editor nor an infoview client can block the other. Responses, notifications
//! and server requests are written by the owning thread only. When no further event is
//! waiting, the pending documents are elaborated (a burst of changes is elaborated once).
//! Nothing is printed to stdout but LSP frames; a side channel that cannot start is reported
//! on stderr and the server serves without it.

use super::document_sync::ServerFaults;
use super::functions::{parse_message, read_lsp_message, serialize_message, write_lsp_message};
use super::types::{DispatchResult, LspSession, RequestDispatcher};
use crate::lsp::infoview::{SideChannel, SideChannelOptions};
use crate::lsp::{JsonRpcError, JsonRpcMessage, JsonValue};
use oxilean_infoview::transport::Incoming;
use std::collections::VecDeque;
use std::io::{self, BufRead, Write};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread;

/// How the server runs.
#[derive(Clone, Debug, Default)]
pub struct ServerOptions {
    /// The infoview side channel (off by default; `oxilean lsp` turns it on).
    pub side_channel: SideChannelOptions,
    /// Planted faults (gate tests only).
    pub faults: ServerFaults,
    /// Log to stderr (`--verbose`).
    pub verbose: bool,
}

impl ServerOptions {
    /// The options of `oxilean lsp`: the side channel on in the default discovery directory.
    pub fn production() -> Self {
        Self {
            side_channel: SideChannelOptions::on(),
            faults: ServerFaults::default(),
            verbose: false,
        }
    }
}

/// The usage text of `oxilean lsp`.
pub const LSP_USAGE: &str = "Usage: oxilean lsp [--no-infoview] [--infoview-dir DIR] [--verbose]
  (also `oxilean serve`, `oxilean --lsp`; a repeated `--lsp` / `--stdio` is accepted)
  --no-infoview        do not start the infoview side channel for oxilean-tui --attach
  --infoview-dir DIR   write the side channel's discovery record into DIR
                       (default: $OXILEAN_INFOVIEW_DIR, else the per-user runtime directory)
  --verbose            log the side channel (the endpoint and its kind, the discovery
                       record, refused navigate requests, the editor's answers to
                       window/showDocument) to stderr
The side channel listens on a Unix socket (mode 0600); when it cannot (the socket path
is too long, binding fails, or the platform has none) it falls back to TCP on 127.0.0.1,
says so on stderr and to the editor's user, and serves only clients that present the
secret of its discovery record (mode 0600).";

impl ServerOptions {
    /// The options of `oxilean lsp ARGS` (the arguments after the subcommand).
    pub fn from_args(args: &[String]) -> Result<Self, String> {
        let mut options = Self::production();
        let mut i = 0;
        while i < args.len() {
            match args[i].as_str() {
                "--lsp" | "--stdio" => {}
                "--no-infoview" => options.side_channel.enabled = false,
                "--infoview-dir" => {
                    i += 1;
                    let dir = args
                        .get(i)
                        .ok_or_else(|| format!("--infoview-dir needs a directory\n{LSP_USAGE}"))?;
                    options.side_channel.dir = Some(std::path::PathBuf::from(dir));
                }
                "--verbose" | "-v" => options.verbose = true,
                other => return Err(format!("unknown argument {other:?}\n{LSP_USAGE}")),
            }
            i += 1;
        }
        Ok(options)
    }
}

/// One event of the server loop.
pub enum ServerEvent {
    /// The body of one LSP message.
    Message(String),
    /// The editor's input ended (`None`: end of file) or failed.
    InputEnded(Option<io::Error>),
    /// A message of a side-channel client.
    Infoview(Incoming),
}

/// Reads LSP messages from `reader` into `events` until the input ends or the loop is gone.
fn read_messages<R: BufRead>(reader: &mut R, events: &Sender<ServerEvent>) {
    loop {
        let event = match read_lsp_message(reader) {
            Ok(body) => ServerEvent::Message(body),
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => ServerEvent::InputEnded(None),
            Err(e) => ServerEvent::InputEnded(Some(e)),
        };
        let ended = matches!(event, ServerEvent::InputEnded(_));
        if events.send(event).is_err() || ended {
            return;
        }
    }
}

/// Starts the side channel and the thread that forwards its client messages into `events`.
fn start_side_channel(
    options: &ServerOptions,
    events: &Sender<ServerEvent>,
) -> Option<SideChannel> {
    if !options.side_channel.enabled {
        return None;
    }
    match SideChannel::start(&options.side_channel) {
        Ok((side, incoming)) => {
            let tx = events.clone();
            let forwarder = thread::Builder::new()
                .name("infoview-incoming".to_string())
                .spawn(move || {
                    for message in incoming {
                        if tx.send(ServerEvent::Infoview(message)).is_err() {
                            return;
                        }
                    }
                });
            if let Err(e) = forwarder {
                eprintln!("oxilean lsp: infoview side channel without client input: {e}");
            }
            // A fallback to TCP is announced in every case (and to the user after `initialize`).
            if let Some(notice) = side.fallback_notice() {
                eprintln!("oxilean lsp: {notice}");
            }
            if options.verbose {
                if let Some(endpoint) = side.endpoint() {
                    eprintln!(
                        "oxilean lsp: infoview side channel at {}",
                        crate::lsp::infoview::side_channel::endpoint_kind(endpoint)
                    );
                }
            }
            Some(side)
        }
        Err(e) => {
            eprintln!("oxilean lsp: infoview side channel not started: {e}");
            None
        }
    }
}

fn write_all<W: Write>(writer: &mut W, messages: Vec<JsonRpcMessage>) -> io::Result<()> {
    for message in messages {
        write_lsp_message(writer, &serialize_message(&message))?;
    }
    Ok(())
}

/// The loop: handles `events` until `exit`, the end of the input, or an error.
pub fn serve<W: Write>(
    events: Receiver<ServerEvent>,
    sender: Sender<ServerEvent>,
    writer: &mut W,
    options: &ServerOptions,
) -> Result<(), String> {
    let mut session = LspSession::new();
    session.faults = options.faults;
    session.verbose = options.verbose;
    session.side_channel = start_side_channel(options, &sender);
    drop(sender);
    let mut queued: VecDeque<ServerEvent> = VecDeque::new();
    let result = loop {
        let event = match queued.pop_front() {
            Some(e) => e,
            None => match events.recv() {
                Ok(e) => e,
                Err(_) => break Ok(()),
            },
        };
        let mut out: Vec<JsonRpcMessage> = Vec::new();
        let mut stop: Option<Result<(), String>> = None;
        match event {
            ServerEvent::Message(raw) => match parse_message(&raw) {
                Ok(msg) => {
                    let mut dispatcher = RequestDispatcher::new(&mut session);
                    match dispatcher.dispatch(&msg) {
                        DispatchResult::Response(response) => out.push(response),
                        DispatchResult::Handled => {}
                        DispatchResult::Exit => stop = Some(Ok(())),
                        DispatchResult::Error(e) => stop = Some(Err(e)),
                    }
                }
                Err(e) => out.push(JsonRpcMessage::error_response(
                    JsonValue::Null,
                    JsonRpcError::parse_error(e),
                )),
            },
            ServerEvent::InputEnded(error) => {
                RequestDispatcher::new(&mut session).flush_pending();
                stop = Some(match error {
                    None => Ok(()),
                    Some(e) => Err(format!("I/O error: {}", e)),
                });
            }
            ServerEvent::Infoview(incoming) => {
                RequestDispatcher::new(&mut session).handle_infoview_message(incoming);
            }
        }
        if stop.is_none() && queued.is_empty() {
            match events.try_recv() {
                Ok(next) => queued.push_back(next),
                Err(TryRecvError::Empty) => {
                    RequestDispatcher::new(&mut session).flush_pending();
                }
                Err(TryRecvError::Disconnected) => {}
            }
        }
        out.extend(session.drain_notifications());
        if let Err(e) = write_all(writer, out) {
            break Err(format!("I/O error: {}", e));
        }
        if let Some(result) = stop {
            break result;
        }
    };
    if let Some(side) = session.side_channel.as_mut() {
        side.shutdown();
    }
    result
}

/// Run the LSP server on stdin / stdout with the given options.
pub fn run_server_stdio(options: &ServerOptions) -> Result<(), String> {
    let (tx, rx) = mpsc::channel();
    let reader_tx = tx.clone();
    thread::Builder::new()
        .name("lsp-stdin".to_string())
        .spawn(move || {
            let stdin = io::stdin();
            let mut reader = stdin.lock();
            read_messages(&mut reader, &reader_tx);
        })
        .map_err(|e| format!("cannot start the input thread: {e}"))?;
    let stdout = io::stdout();
    let mut writer = stdout.lock();
    serve(rx, tx, &mut writer, options)
}

/// Run the LSP server on any reader and writer (tests, embedders). The reader is read on its
/// own thread until it ends; the call returns once the loop has stopped (on `exit`, at the end
/// of the input, or on an error) and the reader has reached its end.
pub fn run_server_with_io<R: BufRead + Send, W: Write>(
    reader: &mut R,
    writer: &mut W,
    options: &ServerOptions,
) -> Result<(), String> {
    let (tx, rx) = mpsc::channel();
    let reader_tx = tx.clone();
    thread::scope(|scope| {
        scope.spawn(move || read_messages(reader, &reader_tx));
        serve(rx, tx, writer, options)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn lsp_arguments_parse() {
        let o = ServerOptions::from_args(&[]).expect("no arguments");
        assert!(o.side_channel.enabled);
        assert!(!o.verbose);
        let o = ServerOptions::from_args(&args(&["--lsp", "--verbose"])).expect("old settings");
        assert!(o.verbose && o.side_channel.enabled);
        let o = ServerOptions::from_args(&args(&["--no-infoview"])).expect("off");
        assert!(!o.side_channel.enabled);
        let o = ServerOptions::from_args(&args(&["--infoview-dir", "d"])).expect("dir");
        assert_eq!(o.side_channel.dir, Some(std::path::PathBuf::from("d")));
        assert!(ServerOptions::from_args(&args(&["--infoview-dir"])).is_err());
        assert!(ServerOptions::from_args(&args(&["--bogus"])).is_err());
    }
}
