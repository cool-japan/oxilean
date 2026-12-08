//! The runner: the command line, the terminal, the sources, and the one event loop.
//!
//! The loop waits on a single std mpsc channel. An input thread puts the terminal's events on
//! it (key presses, mouse, resize); the source thread puts the server's messages on it. Every
//! message goes through [`crate::update::update`], whose effects are carried out here, and the
//! screen is redrawn after every handled message. Layouts are built by the update only when a
//! snapshot, the size or a layout setting changes.

pub mod cli;
pub mod link;
pub mod source;
pub mod terminal;

use crate::message::{Effect, Msg};
use crate::model::{Model, Source};
use crate::theme::ThemeKind;
use crate::update::update;
use crate::view::view;
use cli::{attach_target, initial_cursor, start_mode, Cli};
use link::{start_attach_with, LinkConfig};
use ratatui::backend::CrosstermBackend;
use ratatui::crossterm::event::{self, Event, KeyEventKind};
use ratatui::Terminal;
use source::{start_standalone, Backend};
use std::io::{self, IsTerminal};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

/// Turns terminal events from `read` into messages on `tx` until the receiver is gone or `read`
/// fails. A failed read is not retried: the terminal is gone (or never was one), so the loop
/// sends [`Msg::Stop`] once and ends, and the runner leaves through its normal restore path.
pub fn input_loop<R>(mut read: R, tx: &Sender<Msg>)
where
    R: FnMut() -> io::Result<Event>,
{
    loop {
        let msg = match read() {
            Ok(Event::Key(k)) if k.kind != KeyEventKind::Release => Msg::Key(k),
            Ok(Event::Mouse(m)) => Msg::Mouse(m),
            Ok(Event::Resize(w, h)) => Msg::Resize(w, h),
            Ok(_) => continue,
            Err(e) => {
                let _ = tx.send(Msg::Stop(format!("terminal input failed: {e}")));
                return;
            }
        };
        if tx.send(msg).is_err() {
            return;
        }
    }
}

/// Reads terminal events on a thread of its own and puts them on `tx`.
fn spawn_input(tx: Sender<Msg>) -> io::Result<()> {
    thread::Builder::new()
        .name("tui-input".to_string())
        .spawn(move || input_loop(event::read, &tx))?;
    Ok(())
}

/// Waits for SIGTERM, SIGHUP, SIGINT and SIGQUIT on a thread of its own and turns the first one
/// into [`Msg::Stop`], so the runner restores the terminal before the process ends (closing the
/// terminal tab sends SIGHUP; `kill` sends SIGTERM).
#[cfg(unix)]
fn spawn_signals(tx: Sender<Msg>) -> io::Result<()> {
    use signal_hook::consts::{SIGHUP, SIGINT, SIGQUIT, SIGTERM};
    let mut signals = signal_hook::iterator::Signals::new([SIGTERM, SIGHUP, SIGINT, SIGQUIT])?;
    thread::Builder::new()
        .name("tui-signals".to_string())
        .spawn(move || {
            if let Some(sig) = signals.forever().next() {
                let name = match sig {
                    SIGTERM => "SIGTERM",
                    SIGHUP => "SIGHUP",
                    SIGINT => "SIGINT",
                    SIGQUIT => "SIGQUIT",
                    _ => "a signal",
                };
                let _ = tx.send(Msg::Stop(format!("ended by {name}")));
            }
        })?;
    Ok(())
}

/// Termination signals are not caught on this platform (the console restores itself).
#[cfg(not(unix))]
fn spawn_signals(_tx: Sender<Msg>) -> io::Result<()> {
    Ok(())
}

/// Refuses to start the screen when standard input or output is not a terminal: the input
/// reader would fail at once, and the screen's control sequences would go into a file or pipe.
pub fn require_terminal(stdin_is_tty: bool, stdout_is_tty: bool) -> Result<(), String> {
    match (stdin_is_tty, stdout_is_tty) {
        (true, true) => Ok(()),
        (false, _) => Err(
            "standard input is not a terminal; oxilean-tui is interactive and needs one \
             (use --list-servers for a non-interactive listing)"
                .to_string(),
        ),
        (true, false) => Err(
            "standard output is not a terminal; oxilean-tui draws a full screen and needs one \
             (use --list-servers for a non-interactive listing)"
                .to_string(),
        ),
    }
}

/// Carries out one effect.
fn perform(effect: Effect, backend: &Backend) {
    match effect {
        Effect::Send(m) => backend.send(m),
        Effect::MoveCursor {
            uri,
            position,
            source,
        } => backend.move_cursor(uri, position, source),
        Effect::Copy(text) => {
            // The clipboard sequence goes to the terminal; a failure only loses the copy.
            let _ = terminal::copy_to_clipboard(&mut io::stdout(), &text);
        }
        Effect::ListServers => backend.list_servers(),
        Effect::PickServer(instance) => backend.pick_server(instance),
        Effect::Quit => {}
    }
}

/// `--list-servers`: the servers of the discovery directory and the choice, on stdout.
fn list_servers(cli: &Cli) -> Result<(), String> {
    let dir = cli::discovery_dir(cli)?;
    let entries = oxilean_infoview::transport::probe_dir(
        &dir,
        &oxilean_infoview::transport::ProbeOptions::default(),
    )
    .map_err(|e| format!("{}: {e}", dir.display()))?;
    let ctx = crate::servers::ChoiceContext {
        cwd: std::env::current_dir().ok(),
        explicit: cli::explicit_choice(cli),
        same_workspace_as: None,
        #[cfg(any(test, feature = "planted-faults"))]
        fault: None,
    };
    let now = crate::servers::now_ms();
    if cli.json {
        println!("{}", crate::servers::list_json(&entries, &ctx, now));
    } else {
        println!("servers in {}", dir.display());
        print!("{}", crate::servers::list_text(&entries, &ctx, now));
    }
    Ok(())
}

/// Runs the TUI for `cli`; returns an error text for the user on failure.
pub fn run(cli: Cli) -> Result<(), String> {
    let mode = start_mode(&cli)?;
    if cli.list_servers {
        return list_servers(&cli);
    }
    require_terminal(io::stdin().is_terminal(), io::stdout().is_terminal())?;
    let target = attach_target(&cli)?;
    let config = LinkConfig {
        records_dir: cli
            .infoview_dir
            .clone()
            .or_else(oxilean_infoview::transport::default_dir),
        ..LinkConfig::default()
    };
    let (tx, rx) = mpsc::channel::<Msg>();
    let (source_desc, backend) = match (&target, &cli.file) {
        (Some(t), _) => (
            Source::Attach {
                endpoint: t.describe(),
            },
            start_attach_with(t.clone(), config, tx.clone())
                .map_err(|e| format!("cannot start the attach link: {e}"))?,
        ),
        (None, Some(file)) => {
            if file.is_dir() {
                return Err(format!("{}: is a directory, not a file", file.display()));
            }
            if !file.is_file() {
                return Err(format!("{}: no such file", file.display()));
            }
            (
                Source::Standalone {
                    file: file.display().to_string(),
                },
                start_standalone(
                    file,
                    initial_cursor(&cli),
                    cli.cursor_file.clone(),
                    tx.clone(),
                )
                .map_err(|e| format!("{}: {e}", file.display()))?,
            )
        }
        (None, None) => return Err("give a FILE or --attach (see --help)".to_string()),
    };
    let mut guard = terminal::TerminalGuard::enter().map_err(|e| format!("terminal: {e}"))?;
    let result = event_loop(source_desc, mode, cli.light, &backend, tx, &rx);
    backend.shutdown();
    guard.leave();
    result
}

fn event_loop(
    source: Source,
    mode: crate::model::DisplayMode,
    light: bool,
    backend: &Backend,
    tx: Sender<Msg>,
    rx: &Receiver<Msg>,
) -> Result<(), String> {
    let mut term =
        Terminal::new(CrosstermBackend::new(io::stdout())).map_err(|e| format!("terminal: {e}"))?;
    let size = term.size().map_err(|e| format!("terminal size: {e}"))?;
    let mut model = Model::new(source, (size.width, size.height));
    model.mode = mode;
    if light {
        model.theme = ThemeKind::Light;
    }
    terminal::set_panic_notifier(tx.clone());
    spawn_signals(tx.clone()).map_err(|e| format!("signals: {e}"))?;
    spawn_input(tx).map_err(|e| format!("terminal input: {e}"))?;
    let mut draw = |model: &mut Model| -> Result<(), String> {
        // Catch up with the terminal's present size first: several resizes can be queued
        // behind this frame, and the layout must be made for the frame that is drawn.
        if let Ok(now) = term.size() {
            if (now.width, now.height) != model.size {
                let _ = term.clear();
                let _ = update(model, Msg::Resize(now.width, now.height));
            }
        }
        let mut targets = Vec::new();
        term.draw(|f| targets = view(model, f))
            .map_err(|e| format!("drawing: {e}"))?;
        model.click_targets = targets;
        Ok(())
    };
    // The first frame (the connection hint) before any message.
    let _ = update(&mut model, Msg::Resize(size.width, size.height));
    draw(&mut model)?;
    pump(&mut model, rx, |effect| perform(effect, backend), draw)
}

/// The loop proper: takes messages from `rx`, runs the update, carries out its effects with
/// `perform` and redraws with `draw`, until the model stops running, a [`Msg::Stop`] arrives
/// (returned as the error text) or every sender is gone.
pub fn pump<P, D>(
    model: &mut Model,
    rx: &Receiver<Msg>,
    mut perform: P,
    mut draw: D,
) -> Result<(), String>
where
    P: FnMut(Effect),
    D: FnMut(&mut Model) -> Result<(), String>,
{
    while model.running {
        let Ok(msg) = rx.recv() else {
            break;
        };
        if let Msg::Stop(why) = msg {
            model.running = false;
            return Err(why);
        }
        for effect in update(model, msg) {
            perform(effect);
        }
        if model.running {
            draw(model)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
