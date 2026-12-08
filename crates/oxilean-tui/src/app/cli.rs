//! The command line.
//!
//! ```text
//! oxilean-tui FILE [--line N --col N] [--cursor-file PATH]   standalone
//! oxilean-tui --attach [ENDPOINT] [--server PID | --workspace PATH] [--infoview-dir DIR]
//!                                                            follow `oxilean lsp`
//! oxilean-tui --list-servers [--json] [--infoview-dir DIR]   list the servers, no UI
//! ```
//!
//! Which server `--attach` follows when several run is decided by [`crate::servers`].
//!
//! Lines and columns on the command line and in the cursor file are 1-based, and a column is
//! counted in characters (Unicode scalar values), as editors show it. The TUI converts it to the
//! protocol's UTF-16 column with the file's text.

use crate::model::DisplayMode;
use crate::servers::Explicit;
use clap::Parser;
use oxilean_infoview::transport::Endpoint;
use std::path::{Path, PathBuf};

/// `oxilean-tui`: a terminal infoview for OxiLean.
#[derive(Clone, Debug, Parser)]
#[command(
    name = "oxilean-tui",
    version,
    about = "Terminal infoview for OxiLean: shows the proof state under the cursor",
    long_about = "Terminal infoview for OxiLean. Standalone, it elaborates FILE itself and follows a cursor given by keys, --line/--col or a cursor file. With --attach it follows the editor through the side channel of `oxilean lsp`; when several language servers run (one per editor window), it follows the one whose workspace contains the current directory, the only one, or the one chosen in the server selector (key s)."
)]
pub struct Cli {
    /// The .lean file to elaborate and show (standalone mode).
    #[arg(value_name = "FILE", required_unless_present_any = ["attach", "list_servers"])]
    pub file: Option<PathBuf>,
    /// Initial cursor line (1-based).
    #[arg(long, value_name = "N")]
    pub line: Option<u32>,
    /// Initial cursor column (1-based, in characters).
    #[arg(long, value_name = "N")]
    pub col: Option<u32>,
    /// A file to watch that holds the cursor as `path:line:col` (1-based, column in characters).
    #[arg(long, value_name = "PATH")]
    pub cursor_file: Option<PathBuf>,
    /// Follow `oxilean lsp` through its side channel. ENDPOINT is `127.0.0.1:PORT`, `tcp:PORT`,
    /// `PORT`, `unix:PATH`, a socket path, or a discovery directory; without it the servers
    /// recorded in the default discovery directory are chosen from (see `--server`,
    /// `--workspace`).
    #[arg(long, value_name = "ENDPOINT", num_args = 0..=1, conflicts_with_all = ["file", "line", "col", "cursor_file"])]
    pub attach: Option<Option<String>>,
    /// The discovery directory where the language servers write their records (default:
    /// $OXILEAN_INFOVIEW_DIR, else the per-user runtime directory).
    #[arg(long, value_name = "DIR")]
    pub infoview_dir: Option<PathBuf>,
    /// Follow the language server with this process id (with --attach; see --list-servers).
    #[arg(long, value_name = "PID", conflicts_with = "workspace")]
    pub server: Option<u32>,
    /// Follow the language server whose workspace folders contain PATH (with --attach).
    #[arg(long, value_name = "PATH")]
    pub workspace: Option<PathBuf>,
    /// List the language servers of the discovery directory (live and stale) and the one
    /// --attach would follow from the current directory, then exit.
    #[arg(long, conflicts_with_all = ["file", "attach", "line", "col", "cursor_file"])]
    pub list_servers: bool,
    /// With --list-servers: print JSON instead of a table.
    #[arg(long, requires = "list_servers")]
    pub json: bool,
    /// The display mode to start in: compact, tableau, tree, data-flow, effect-flow (or 1-5).
    #[arg(long, value_name = "MODE", default_value = "tableau")]
    pub mode: String,
    /// Start with the light theme.
    #[arg(long)]
    pub light: bool,
}

/// Where `--attach` connects.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AttachTarget {
    /// Choose among the servers recorded in this discovery directory (checked again before
    /// every connection: a restarted server listens elsewhere), by the rules of
    /// [`crate::servers`], with the command line's choice.
    Discovery {
        /// The directory.
        dir: PathBuf,
        /// `--server` / `--workspace`.
        explicit: Explicit,
    },
    /// Connect to this endpoint.
    Endpoint(Endpoint),
}

impl AttachTarget {
    /// The discovery target of `dir` without a command-line choice.
    pub fn discovery(dir: PathBuf) -> Self {
        AttachTarget::Discovery {
            dir,
            explicit: Explicit::None,
        }
    }

    /// How the target is described to the user.
    pub fn describe(&self) -> String {
        match self {
            AttachTarget::Discovery { dir, .. } => {
                format!("the discovery directory {}", dir.display())
            }
            AttachTarget::Endpoint(e) => e.describe(),
        }
    }
}

/// Parses an `--attach` value (see [`Cli::attach`]).
pub fn parse_endpoint(value: &str) -> Result<AttachTarget, String> {
    let v = value.trim();
    if let Some(rest) = v.strip_prefix("unix:") {
        return Ok(AttachTarget::Endpoint(Endpoint::Unix {
            path: PathBuf::from(rest),
        }));
    }
    let port_text = v
        .strip_prefix("tcp:")
        .or_else(|| v.strip_prefix("127.0.0.1:"))
        .or_else(|| v.strip_prefix("localhost:"))
        .unwrap_or(v);
    if !port_text.is_empty() && port_text.chars().all(|c| c.is_ascii_digit()) {
        return port_text
            .parse::<u16>()
            .map(|port| {
                AttachTarget::Endpoint(Endpoint::Tcp {
                    host: "127.0.0.1".to_string(),
                    port,
                })
            })
            .map_err(|e| format!("{v}: not a port: {e}"));
    }
    let path = Path::new(v);
    if path.is_dir() {
        return Ok(AttachTarget::discovery(path.to_path_buf()));
    }
    if path.exists() {
        return Ok(AttachTarget::Endpoint(Endpoint::Unix {
            path: path.to_path_buf(),
        }));
    }
    Err(format!(
        "{v}: not an endpoint (expected 127.0.0.1:PORT, tcp:PORT, PORT, unix:PATH, a socket or a discovery directory)"
    ))
}

/// The discovery directory of `cli`: `--infoview-dir`, else the default one.
pub fn discovery_dir(cli: &Cli) -> Result<PathBuf, String> {
    cli.infoview_dir
        .clone()
        .or_else(oxilean_infoview::transport::default_dir)
        .ok_or_else(|| {
            "no discovery directory: set OXILEAN_INFOVIEW_DIR, pass --infoview-dir DIR, or pass an endpoint to --attach"
                .to_string()
        })
}

/// The command line's choice of a server (`--server` / `--workspace`).
pub fn explicit_choice(cli: &Cli) -> Explicit {
    match (&cli.server, &cli.workspace) {
        (Some(pid), _) => Explicit::Pid(*pid),
        (None, Some(path)) => Explicit::Workspace(path.clone()),
        (None, None) => Explicit::None,
    }
}

/// The attach target of `cli`, if `--attach` was given.
pub fn attach_target(cli: &Cli) -> Result<Option<AttachTarget>, String> {
    let explicit = explicit_choice(cli);
    if cli.attach.is_none() && !cli.list_servers && explicit != Explicit::None {
        return Err("--server and --workspace go with --attach (or --list-servers)".to_string());
    }
    match &cli.attach {
        None => Ok(None),
        Some(Some(v)) => match parse_endpoint(v)? {
            AttachTarget::Discovery { dir, .. } => {
                Ok(Some(AttachTarget::Discovery { dir, explicit }))
            }
            AttachTarget::Endpoint(_) if explicit != Explicit::None => Err(
                "--server and --workspace choose among the recorded servers: give --attach without an endpoint (or with a discovery directory)"
                    .to_string(),
            ),
            endpoint => Ok(Some(endpoint)),
        },
        Some(None) => Ok(Some(AttachTarget::Discovery {
            dir: discovery_dir(cli)?,
            explicit,
        })),
    }
}

/// The start mode of `cli`.
pub fn start_mode(cli: &Cli) -> Result<DisplayMode, String> {
    DisplayMode::parse(&cli.mode).ok_or_else(|| {
        format!(
            "unknown mode {}: expected compact, tableau, tree, data-flow, effect-flow or 1-5",
            cli.mode
        )
    })
}

/// A cursor read from the command line or the cursor file: 0-based line, 0-based column in
/// characters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CharCursor {
    /// 0-based line.
    pub line: u32,
    /// 0-based column in characters.
    pub col: u32,
}

/// The initial cursor of `cli` (`--line` / `--col`, 1-based), if given.
pub fn initial_cursor(cli: &Cli) -> Option<CharCursor> {
    if cli.line.is_none() && cli.col.is_none() {
        return None;
    }
    Some(CharCursor {
        line: cli.line.unwrap_or(1).saturating_sub(1),
        col: cli.col.unwrap_or(1).saturating_sub(1),
    })
}

/// Parses the content of a cursor file: `path:line:col` (1-based; the path may contain `:`).
pub fn parse_cursor_file(content: &str) -> Result<(PathBuf, CharCursor), String> {
    let text = content.trim();
    let mut parts = text.rsplitn(3, ':');
    let col = parts.next();
    let line = parts.next();
    let path = parts.next();
    match (path, line, col) {
        (Some(p), Some(l), Some(c)) if !p.is_empty() => {
            let line: u32 = l
                .trim()
                .parse()
                .map_err(|e| format!("cursor file: line {l:?}: {e}"))?;
            let col: u32 = c
                .trim()
                .parse()
                .map_err(|e| format!("cursor file: column {c:?}: {e}"))?;
            Ok((
                PathBuf::from(p),
                CharCursor {
                    line: line.saturating_sub(1),
                    col: col.saturating_sub(1),
                },
            ))
        }
        _ => Err(format!(
            "cursor file: expected path:line:col, found {text:?}"
        )),
    }
}

/// The UTF-16 column of character column `col` on line `line` of `text`, both clamped to the
/// text (a line past the end is the last line; a column past the end is the line's end, before
/// a `\r`). Returns `(line, utf16_column)`, converted by the mapper every tool uses
/// ([`oxilean_parse::PositionMap`]).
pub fn char_to_utf16(text: &str, cursor: CharCursor) -> (u32, u32) {
    let map = oxilean_parse::PositionMap::new(text);
    let last = map.line_count().saturating_sub(1);
    let li = usize::try_from(cursor.line).unwrap_or(usize::MAX).min(last);
    let start = map.line_start_byte(li).unwrap_or(0);
    let line = map.line_text(li).unwrap_or("").trim_end_matches('\r');
    let col = usize::try_from(cursor.col).unwrap_or(usize::MAX);
    let in_line = line.char_indices().nth(col).map_or(line.len(), |(b, _)| b);
    let pos = map.byte_to_lsp(start + in_line);
    (pos.line, pos.character)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endpoints_parse() {
        assert_eq!(
            parse_endpoint("127.0.0.1:4711"),
            Ok(AttachTarget::Endpoint(Endpoint::Tcp {
                host: "127.0.0.1".into(),
                port: 4711
            }))
        );
        assert_eq!(parse_endpoint("tcp:80"), parse_endpoint("80"));
        assert_eq!(
            parse_endpoint("unix:/x/s.sock"),
            Ok(AttachTarget::Endpoint(Endpoint::Unix {
                path: PathBuf::from("/x/s.sock")
            }))
        );
        assert!(parse_endpoint("99999").is_err());
        let dir = std::env::temp_dir();
        assert_eq!(
            parse_endpoint(&dir.to_string_lossy()),
            Ok(AttachTarget::discovery(dir.clone()))
        );
        assert!(parse_endpoint("no-such-thing-here-xyz").is_err());
    }

    #[test]
    fn cursor_file_lines_parse_from_the_right() {
        let (p, c) = parse_cursor_file("C:/work/a.lean:3:5\n").expect("valid");
        assert_eq!(p, PathBuf::from("C:/work/a.lean"));
        assert_eq!(c, CharCursor { line: 2, col: 4 });
        assert!(parse_cursor_file("a.lean:3").is_err());
        assert!(parse_cursor_file("a.lean:x:1").is_err());
    }

    #[test]
    fn char_columns_become_utf16_columns() {
        // `h𝔸` : 𝔸 is outside the BMP (2 UTF-16 units).
        let text = "line one\n  exact h𝔸 h𝔹\n";
        assert_eq!(
            char_to_utf16(text, CharCursor { line: 1, col: 10 }),
            (1, 11)
        );
        assert_eq!(char_to_utf16(text, CharCursor { line: 1, col: 2 }), (1, 2));
        // Clamped: past the line's end, past the last line.
        assert_eq!(char_to_utf16(text, CharCursor { line: 0, col: 99 }), (0, 8));
        assert_eq!(char_to_utf16(text, CharCursor { line: 9, col: 0 }), (2, 0));
    }

    #[test]
    fn cli_requires_a_file_or_attach() {
        assert!(Cli::try_parse_from(["oxilean-tui"]).is_err());
        let c = Cli::try_parse_from(["oxilean-tui", "a.lean", "--line", "3", "--col", "4"])
            .expect("valid");
        assert_eq!(initial_cursor(&c), Some(CharCursor { line: 2, col: 3 }));
        let a = Cli::try_parse_from(["oxilean-tui", "--attach"]).expect("valid");
        assert_eq!(a.attach, Some(None));
        let b = Cli::try_parse_from(["oxilean-tui", "--attach", "tcp:9"]).expect("valid");
        assert_eq!(b.attach, Some(Some("tcp:9".to_string())));
        assert!(Cli::try_parse_from(["oxilean-tui", "a.lean", "--attach"]).is_err());
        assert_eq!(start_mode(&c), Ok(DisplayMode::Tableau));
    }
}
