//! Several language servers at once: the rows of the server selector, the rule that chooses
//! the server `oxilean-tui --attach` follows, and the text of `oxilean-tui --list-servers`.
//!
//! # The choice
//!
//! Every `oxilean lsp` writes its own discovery record (one per editor window). Among the live
//! servers (see [`oxilean_infoview::transport::probe`]: stale records are skipped):
//!
//! 1. after the followed server ended, only the servers with the **same workspace folders**
//!    count (one: follow it; several: the selector; none: wait for one and say so);
//! 2. an **explicit choice** wins: `--server PID` (wait until that process is live) or
//!    `--workspace PATH` (the servers whose workspace folders contain PATH, the most specific
//!    folder first);
//! 3. otherwise the servers whose workspace folders **contain the current directory**; when
//!    several folders contain it, the most specific one (the deepest) counts, so a server of
//!    `/w/a/b` wins over one of `/w/a` for a directory in `/w/a/b`;
//! 4. otherwise, with **exactly one** live server, that one;
//! 5. otherwise the **selector** (two or more live servers, none chosen by the rules above), or
//!    a wait (no live server).
//!
//! Folders are compared as paths: `file://` URIs percent-decoded, both sides made canonical
//! (`/tmp` and `/private/tmp` agree on macOS), by whole path components (`/w/a` does not
//! contain `/w/ab`). Two servers whose editors named no folder have the same "no folder"
//! workspace.

#[cfg(not(any(test, feature = "planted-faults")))]
use crate::faults::ChoiceFault;
#[cfg(any(test, feature = "planted-faults"))]
pub use crate::faults::ChoiceFault;
use oxilean_infoview::protocol::ServerInstance;
use oxilean_infoview::transport::discovery::{containment_depth, same_workspace, uri_to_path};
use oxilean_infoview::transport::{ServerEntry, ServerState};
use std::path::{Path, PathBuf};

/// One live server as the selector and the status bar show it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerRow {
    /// The server process.
    pub instance: ServerInstance,
    /// How long it has been running, in seconds, when it was checked.
    pub age_secs: u64,
    /// The server program (`oxilean-lsp 0.1.7`).
    pub server: String,
    /// The workspace folders (file URIs).
    pub workspace_folders: Vec<String>,
    /// The file in focus.
    pub file_uri: Option<String>,
    /// The editor.
    pub editor: Option<String>,
    /// The endpoint, as shown.
    pub endpoint: String,
}

impl ServerRow {
    /// The row of a live entry (`None` for a stale one).
    pub fn from_entry(entry: &ServerEntry, now_ms: u64) -> Option<Self> {
        let record = entry.record.as_ref()?;
        let live = entry.live()?;
        Some(Self {
            instance: record.instance(),
            age_secs: now_ms.saturating_sub(record.started_at_ms) / 1000,
            server: format!("{} {}", live.server.name, live.server.version),
            workspace_folders: record.workspace_folders.clone(),
            file_uri: live.file_uri.clone(),
            editor: live.editor.clone(),
            endpoint: record.endpoint.describe(),
        })
    }

    /// The process id.
    pub fn pid(&self) -> u32 {
        self.instance.pid
    }

    /// The workspace as shown (the folders' paths, or "(no workspace folder)").
    pub fn workspace_label(&self) -> String {
        workspace_label(&self.workspace_folders)
    }
}

/// Folders as shown: their paths joined by `, `, or "(no workspace folder)".
pub fn workspace_label(folders: &[String]) -> String {
    if folders.is_empty() {
        return "(no workspace folder)".to_string();
    }
    folders
        .iter()
        .map(|f| uri_to_path(f).map_or_else(|| f.clone(), |p| p.display().to_string()))
        .collect::<Vec<_>>()
        .join(", ")
}

/// An age as shown (`12s`, `5m`, `3h`, `2d`).
pub fn age_text(secs: u64) -> String {
    match secs {
        s if s < 60 => format!("{s}s"),
        s if s < 3600 => format!("{}m", s / 60),
        s if s < 86_400 => format!("{}h", s / 3600),
        s => format!("{}d", s / 86_400),
    }
}

/// The current time in milliseconds since the Unix epoch.
pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// A choice given on the command line.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum Explicit {
    /// None: the rules decide.
    #[default]
    None,
    /// `--server PID`.
    Pid(u32),
    /// `--workspace PATH`.
    Workspace(PathBuf),
}

/// What the choice depends on besides the live servers.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct ChoiceContext {
    /// The current directory of the TUI.
    pub cwd: Option<PathBuf>,
    /// The command line's choice.
    pub explicit: Explicit,
    /// After the followed server ended: its workspace folders (only servers with the same
    /// folders count).
    pub same_workspace_as: Option<Vec<String>>,
    /// A planted fault (feature `planted-faults`).
    #[cfg(any(test, feature = "planted-faults"))]
    pub fault: Option<ChoiceFault>,
}

impl ChoiceContext {
    /// Whether `fault` is planted (never without the feature `planted-faults`).
    #[cfg(any(test, feature = "planted-faults"))]
    fn planted(&self, fault: ChoiceFault) -> bool {
        self.fault == Some(fault)
    }

    /// Whether `fault` is planted: never, without the feature `planted-faults`.
    #[cfg(not(any(test, feature = "planted-faults")))]
    fn planted(&self, _fault: ChoiceFault) -> bool {
        false
    }
}

/// Why a server is followed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FollowWhy {
    /// The followed server ended and this one has the same workspace folders.
    SameWorkspace,
    /// `--server PID`.
    ExplicitPid,
    /// `--workspace PATH` contains the path.
    ExplicitWorkspace,
    /// Its workspace folders contain the current directory.
    CwdInWorkspace,
    /// It is the only live server.
    OnlyServer,
    /// The planted fault: the newest server.
    Newest,
}

/// Why the selector is shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AskWhy {
    /// Several live servers have the workspace folders of the server that ended.
    SeveralSameWorkspace,
    /// Several live servers have the folder of `--workspace`.
    SeveralForWorkspace,
    /// Several live servers have the folder that contains the current directory.
    SeveralForCwd,
    /// Several live servers, none of whose folders contains the current directory.
    NotUnique,
}

/// Why nothing is followed yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WaitWhy {
    /// No live server.
    NoServer,
    /// The followed server ended; no live server with its workspace folders.
    Workspace(Vec<String>),
    /// `--server PID` is not live.
    Pid(u32),
    /// No live server for `--workspace PATH`.
    NoServerFor(PathBuf),
}

impl WaitWhy {
    /// The status text.
    pub fn text(&self, stale: usize) -> String {
        let stale = if stale > 0 {
            format!(
                " ({stale} stale record{} skipped)",
                if stale == 1 { "" } else { "s" }
            )
        } else {
            String::new()
        };
        match self {
            WaitWhy::NoServer => {
                format!("no infoview server running yet; waiting for `oxilean lsp`{stale}")
            }
            WaitWhy::Workspace(f) => format!(
                "the server for {ws} ended; waiting for a new `oxilean lsp` on {ws}{stale}",
                ws = workspace_label(f)
            ),
            WaitWhy::Pid(p) => format!("waiting for server pid {p} (--server){stale}"),
            WaitWhy::NoServerFor(p) => format!(
                "no live server for {} (--workspace); waiting{stale}",
                p.display()
            ),
        }
    }
}

/// The servers of `entries` that run but speak another protocol version, as a sentence (`None`
/// when there is none): they are not followed, and the waiting text says why.
pub fn other_version_note(entries: &[ServerEntry]) -> Option<String> {
    let found: Vec<String> = entries
        .iter()
        .filter_map(|e| match &e.state {
            ServerState::Stale(oxilean_infoview::transport::StaleReason::OtherVersion(v)) => {
                Some(format!("pid {} speaks protocol {v}", e.pid))
            }
            _ => None,
        })
        .collect();
    if found.is_empty() {
        return None;
    }
    Some(format!(
        "{}; this oxilean-tui speaks protocol {}: use an oxilean-tui of the same release",
        found.join(", "),
        oxilean_infoview::PROTOCOL_VERSION
    ))
}

/// The waiting text for `why`, naming servers of another protocol version among `entries`.
pub fn wait_text(why: &WaitWhy, entries: &[ServerEntry], stale: usize) -> String {
    match other_version_note(entries) {
        Some(note) => format!("{} · {note}", why.text(stale)),
        None => why.text(stale),
    }
}

/// The outcome of the choice: indices into the live servers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Choice {
    /// Follow this server.
    Follow(usize, FollowWhy),
    /// Show the selector with these servers.
    Ask(Vec<usize>, AskWhy),
    /// Nothing to follow yet.
    Wait(WaitWhy),
}

/// The servers whose folders contain `path`, at the deepest containing folder.
fn deepest_containing(live: &[ServerRow], path: &Path) -> Vec<usize> {
    let depth = |r: &ServerRow| {
        r.workspace_folders
            .iter()
            .filter_map(|f| containment_depth(f, path))
            .max()
    };
    let depths: Vec<Option<usize>> = live.iter().map(depth).collect();
    let Some(best) = depths.iter().flatten().max().copied() else {
        return Vec::new();
    };
    depths
        .iter()
        .enumerate()
        .filter(|(_, d)| **d == Some(best))
        .map(|(i, _)| i)
        .collect()
}

/// Chooses among `live` (the live servers, newest first) by the rules of the module
/// documentation.
pub fn choose(live: &[ServerRow], ctx: &ChoiceContext) -> Choice {
    if ctx.planted(ChoiceFault::NewestServerWins) && ctx.same_workspace_as.is_none() {
        let newest = live
            .iter()
            .enumerate()
            .max_by_key(|(_, r)| r.instance.started_at_ms)
            .map(|(i, _)| i);
        return match newest {
            Some(i) => Choice::Follow(i, FollowWhy::Newest),
            None => Choice::Wait(WaitWhy::NoServer),
        };
    }
    if let Some(folders) = &ctx.same_workspace_as {
        let same: Vec<usize> = live
            .iter()
            .enumerate()
            .filter(|(_, r)| same_workspace(&r.workspace_folders, folders))
            .map(|(i, _)| i)
            .collect();
        return match same.as_slice() {
            [one] => Choice::Follow(*one, FollowWhy::SameWorkspace),
            [] => Choice::Wait(WaitWhy::Workspace(folders.clone())),
            _ => Choice::Ask(same, AskWhy::SeveralSameWorkspace),
        };
    }
    match &ctx.explicit {
        Explicit::Pid(pid) => {
            return match live.iter().position(|r| r.pid() == *pid) {
                Some(i) => Choice::Follow(i, FollowWhy::ExplicitPid),
                None => Choice::Wait(WaitWhy::Pid(*pid)),
            }
        }
        Explicit::Workspace(path) => {
            let found = deepest_containing(live, path);
            return match found.as_slice() {
                [one] => Choice::Follow(*one, FollowWhy::ExplicitWorkspace),
                [] => Choice::Wait(WaitWhy::NoServerFor(path.clone())),
                _ => Choice::Ask(found, AskWhy::SeveralForWorkspace),
            };
        }
        Explicit::None => {}
    }
    if let Some(cwd) = &ctx.cwd {
        let found = deepest_containing(live, cwd);
        match found.as_slice() {
            [one] => return Choice::Follow(*one, FollowWhy::CwdInWorkspace),
            [] => {}
            _ => return Choice::Ask(found, AskWhy::SeveralForCwd),
        }
    }
    match live.len() {
        0 => Choice::Wait(WaitWhy::NoServer),
        1 => Choice::Follow(0, FollowWhy::OnlyServer),
        _ => Choice::Ask((0..live.len()).collect(), AskWhy::NotUnique),
    }
}

/// The text of the choice for `--list-servers` and the status line.
pub fn choice_text(live: &[ServerRow], choice: &Choice, stale: usize) -> String {
    let name = |i: &usize| {
        live.get(*i).map_or_else(String::new, |r| {
            format!("pid {} ({})", r.pid(), r.workspace_label())
        })
    };
    match choice {
        Choice::Follow(i, why) => {
            let why = match why {
                FollowWhy::SameWorkspace => "same workspace as the server that ended",
                FollowWhy::ExplicitPid => "--server",
                FollowWhy::ExplicitWorkspace => "--workspace",
                FollowWhy::CwdInWorkspace => "its workspace contains the current directory",
                FollowWhy::OnlyServer => "the only live server",
                FollowWhy::Newest => "the newest server (planted fault)",
            };
            format!("attach follows {}: {why}", name(i))
        }
        Choice::Ask(list, why) => {
            let why = match why {
                AskWhy::SeveralSameWorkspace => {
                    "several servers have the workspace of the one that ended"
                }
                AskWhy::SeveralForWorkspace => "several servers have the folder of --workspace",
                AskWhy::SeveralForCwd => "several servers have the folder of the current directory",
                AskWhy::NotUnique => {
                    "several live servers and none has the current directory in its workspace"
                }
            };
            format!(
                "attach shows the server selector: {why} ({})",
                list.iter().map(name).collect::<Vec<_>>().join("; ")
            )
        }
        Choice::Wait(why) => format!("attach waits: {}", why.text(stale)),
    }
}

/// One line per record for `--list-servers` (live and stale), then the choice.
pub fn list_text(entries: &[ServerEntry], ctx: &ChoiceContext, now: u64) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "{:<8} {:<5} {:<6} {:<34} {:<22} {:<10} ENDPOINT\n",
        "PID", "AGE", "STATE", "WORKSPACE", "FILE", "EDITOR"
    ));
    for e in entries {
        let age = e.record.as_ref().map_or_else(
            || "-".to_string(),
            |r| age_text(now.saturating_sub(r.started_at_ms) / 1000),
        );
        let endpoint = e
            .record
            .as_ref()
            .map_or_else(|| "-".to_string(), |r| r.endpoint.describe());
        match &e.state {
            ServerState::Live(live) => out.push_str(&format!(
                "{:<8} {:<5} {:<6} {:<34} {:<22} {:<10} {endpoint}\n",
                e.pid,
                age,
                "live",
                workspace_label(e.workspace_folders()),
                live.file_uri
                    .as_deref()
                    .map_or_else(|| "-".to_string(), crate::text::file_name_of_uri),
                live.editor.as_deref().unwrap_or("-"),
            )),
            ServerState::Stale(reason) => out.push_str(&format!(
                "{:<8} {:<5} {:<6} {:<34} {}\n",
                e.pid,
                age,
                "stale",
                workspace_label(e.workspace_folders()),
                reason.describe()
            )),
        }
    }
    let live: Vec<ServerRow> = entries
        .iter()
        .filter_map(|e| ServerRow::from_entry(e, now))
        .collect();
    let stale = entries.len() - live.len();
    out.push_str(&choice_text(&live, &choose(&live, ctx), stale));
    out.push('\n');
    if let Some(note) = other_version_note(entries) {
        out.push_str(&note);
        out.push('\n');
    }
    out
}

/// The same as JSON (one array of objects), for scripts.
pub fn list_json(entries: &[ServerEntry], ctx: &ChoiceContext, now: u64) -> String {
    use serde_json::{json, Value};
    let live: Vec<ServerRow> = entries
        .iter()
        .filter_map(|e| ServerRow::from_entry(e, now))
        .collect();
    let choice = choose(&live, ctx);
    let chosen = match &choice {
        Choice::Follow(i, _) => live.get(*i).map(|r| r.pid()),
        _ => None,
    };
    let servers: Vec<Value> = entries
        .iter()
        .map(|e| {
            let (state, reason, file, editor) = match &e.state {
                ServerState::Live(l) => ("live", None, l.file_uri.clone(), l.editor.clone()),
                ServerState::Stale(r) => ("stale", Some(r.describe()), None, None),
            };
            json!({
                "pid": e.pid,
                "started_at_ms": e.record.as_ref().map(|r| r.started_at_ms),
                "state": state,
                "reason": reason,
                "workspace_folders": e.workspace_folders(),
                "file_uri": file,
                "editor": editor,
                "endpoint": e.record.as_ref().map(|r| r.endpoint.describe()),
                "record": e.path.display().to_string(),
            })
        })
        .collect();
    let value = json!({
        "protocol_version": oxilean_infoview::PROTOCOL_VERSION,
        "servers": servers,
        "choice": choice_text(&live, &choice, entries.len() - live.len()),
        "chosen_pid": chosen,
    });
    serde_json::to_string_pretty(&value).unwrap_or_else(|e| format!("{{\"error\":\"{e}\"}}"))
}
