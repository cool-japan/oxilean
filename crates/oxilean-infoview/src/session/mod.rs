//! The file session: a file, its last elaboration, re-elaboration when it changes (modification
//! time and size polled, debounced; std only), and snapshots for any cursor. Both the TUI's
//! standalone mode and the LSP side channel use it.
//!
//! - [`FileSession`]: on the caller's thread (`poll`, `snapshot`, `set_source` for an editor
//!   buffer);
//! - [`SessionThread`]: a session on its own thread that sends protocol messages
//!   ([`SessionEvent`]) when the file or the cursor changes.

mod file;
mod thread;

pub use file::{FileSession, FileStamp, PollOutcome, SessionOptions};
pub use thread::{SessionEvent, SessionThread};

use std::path::Path;

/// The `file://` URI of `path` (made absolute against the current directory; characters
/// outside `A-Z a-z 0-9 - . _ ~ /` percent-encoded; a Windows drive path gets a leading `/`).
pub fn file_uri(path: &Path) -> String {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map(|d| d.join(path))
            .unwrap_or_else(|_| path.to_path_buf())
    };
    let text = absolute.to_string_lossy().replace('\\', "/");
    let mut out = String::from("file://");
    if !text.starts_with('/') {
        out.push('/');
    }
    for b in text.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => {
                out.push(b as char)
            }
            b':' if out.len() <= 10 => out.push(':'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}
