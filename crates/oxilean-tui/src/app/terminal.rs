//! The terminal: raw mode, alternate screen and mouse capture on start; restored on every exit
//! path (normal return, error, and panic through a hook installed before the screen is
//! changed). Also the OSC 52 clipboard sequence.

use crate::message::Msg;
use ratatui::crossterm::cursor::{Hide, Show};
use ratatui::crossterm::event::{DisableMouseCapture, EnableMouseCapture};
use ratatui::crossterm::execute;
use ratatui::crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use std::io::{self, Write};
use std::sync::mpsc::Sender;
use std::sync::{Mutex, Once};

/// Writes the sequences that undo [`write_enter`] to `out` (mouse capture off, main screen, cursor
/// shown). Raw mode is switched off separately ([`restore`]).
pub fn write_restore<W: Write>(out: &mut W) -> io::Result<()> {
    execute!(out, DisableMouseCapture, LeaveAlternateScreen, Show)
}

/// Writes the sequences that prepare the screen to `out` (alternate screen, mouse capture,
/// cursor hidden).
pub fn write_enter<W: Write>(out: &mut W) -> io::Result<()> {
    execute!(out, EnterAlternateScreen, EnableMouseCapture, Hide)
}

/// Restores the terminal: raw mode off and [`write_restore`] on stdout. Safe to call more than
/// once.
pub fn restore() {
    // Each step is attempted even if the one before failed: the terminal must come back.
    let _ = disable_raw_mode();
    let mut out = io::stdout();
    let _ = write_restore(&mut out);
    let _ = out.flush();
}

static HOOK: Once = Once::new();

/// Where the panic hook reports a panic of any thread, so the event loop ends instead of
/// drawing on a terminal that was already restored.
static NOTIFY: Mutex<Option<Sender<Msg>>> = Mutex::new(None);

/// Makes the panic hook send [`Msg::Stop`] on `tx` after it restored the terminal.
pub fn set_panic_notifier(tx: Sender<Msg>) {
    if let Ok(mut slot) = NOTIFY.lock() {
        *slot = Some(tx);
    }
}

/// Installs (once) a panic hook that restores the terminal before the previous hook prints the
/// panic, then tells the event loop to end (see [`set_panic_notifier`]).
pub fn install_panic_hook() {
    HOOK.call_once(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            restore();
            previous(info);
            notify_panic(&info.to_string());
        }));
    });
}

/// Sends the stop message for a panic described by `what` (never blocks: a lock held by the
/// panicking thread is skipped).
pub fn notify_panic(what: &str) {
    if let Ok(slot) = NOTIFY.try_lock() {
        if let Some(tx) = slot.as_ref() {
            let _ = tx.send(Msg::Stop(format!("a thread panicked: {what}")));
        }
    }
}

/// The terminal set up for the TUI; dropping it restores the terminal.
pub struct TerminalGuard {
    active: bool,
}

impl TerminalGuard {
    /// Installs the panic hook, then switches to raw mode, the alternate screen and mouse
    /// capture.
    pub fn enter() -> io::Result<Self> {
        install_panic_hook();
        enable_raw_mode()?;
        let mut out = io::stdout();
        if let Err(e) = write_enter(&mut out) {
            restore();
            return Err(e);
        }
        Ok(Self { active: true })
    }

    /// Restores the terminal now.
    pub fn leave(&mut self) {
        if self.active {
            restore();
            self.active = false;
        }
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        self.leave();
    }
}

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Standard base64 (RFC 4648, with padding).
pub fn base64(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = [
            chunk[0],
            chunk.get(1).copied().unwrap_or(0),
            chunk.get(2).copied().unwrap_or(0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= chunk.len() {
                let idx = usize::try_from((n >> (18 - 6 * i)) & 63).unwrap_or(0);
                out.push(char::from(BASE64[idx]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// The OSC 52 sequence that puts `text` on the system clipboard (works over SSH and in tmux
/// with `set-clipboard on`, when the terminal supports it).
pub fn osc52(text: &str) -> String {
    format!("\x1b]52;c;{}\x07", base64(text.as_bytes()))
}

/// Writes the OSC 52 sequence for `text` to `out`.
pub fn copy_to_clipboard<W: Write>(out: &mut W, text: &str) -> io::Result<()> {
    out.write_all(osc52(text).as_bytes())?;
    out.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_rfc4648_vectors() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
        assert_eq!(base64("⊢ p".as_bytes()), "4oqiIHA=");
    }

    #[test]
    fn osc52_wraps_the_payload() {
        assert_eq!(osc52("hp : p"), "\x1b]52;c;aHAgOiBw\x07");
        let mut out = Vec::new();
        copy_to_clipboard(&mut out, "x").expect("write");
        assert_eq!(out, b"\x1b]52;c;eA==\x07");
    }

    #[test]
    fn restore_leaves_the_alternate_screen_and_shows_the_cursor() {
        let mut out = Vec::new();
        write_restore(&mut out).expect("write");
        let s = String::from_utf8_lossy(&out);
        assert!(s.contains("\x1b[?1049l"), "{s:?}");
        assert!(s.contains("\x1b[?25h"), "{s:?}");
        assert!(s.contains("\x1b[?1000l"), "{s:?}");
        let mut enter = Vec::new();
        write_enter(&mut enter).expect("write");
        let e = String::from_utf8_lossy(&enter);
        assert!(e.contains("\x1b[?1049h"), "{e:?}");
    }
}
