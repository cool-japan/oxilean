//! G-a (step 2k): the choice of the server `oxilean-tui --attach` follows, as a table over the
//! live servers (none, A, A and B), the current directory (inside A, outside both) and every
//! command-line choice; the reconnect rule; nested and look-alike folders. The planted fault
//! `NewestServerWins` must break the table. Workspace folders are real directories below
//! `std::env::temp_dir()` (the comparison makes paths canonical).

use oxilean_infoview::protocol::ServerInstance;
use oxilean_tui::servers::{
    choose, AskWhy, Choice, ChoiceContext, ChoiceFault, Explicit, FollowWhy, ServerRow, WaitWhy,
};
use std::path::{Path, PathBuf};

struct Dirs {
    root: PathBuf,
    a: PathBuf,
    b: PathBuf,
    outside: PathBuf,
}

fn dirs(label: &str) -> Dirs {
    let root = std::env::temp_dir().join(format!("oxt-choose-{label}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    for p in [
        root.join("ws_a").join("src"),
        root.join("ws_b"),
        root.join("elsewhere"),
    ] {
        std::fs::create_dir_all(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
    }
    Dirs {
        a: root.join("ws_a"),
        b: root.join("ws_b"),
        outside: root.join("elsewhere"),
        root,
    }
}

fn uri(p: &Path) -> String {
    format!("file://{}", p.display())
}

/// A live server row: `pid`, started at `started` (later = newer), on `folders`.
fn row(pid: u32, started: u64, folders: &[&Path]) -> ServerRow {
    ServerRow {
        instance: ServerInstance::new(pid, started),
        age_secs: 0,
        server: "oxilean-lsp test".to_string(),
        workspace_folders: folders.iter().map(|p| uri(p)).collect(),
        file_uri: None,
        editor: None,
        endpoint: "test".to_string(),
    }
}

const PID_A: u32 = 4101;
const PID_B: u32 = 4102;

/// The expected outcome, by process ids (the live list is ordered newest first, as
/// `probe_dir` orders it: B is newer than A).
#[derive(Debug, PartialEq, Eq)]
enum Want {
    Follow(u32, FollowWhy),
    Ask(Vec<u32>, AskWhy),
    Wait(WaitWhy),
}

fn as_want(live: &[ServerRow], c: Choice) -> Want {
    let pid = |i: usize| live[i].pid();
    match c {
        Choice::Follow(i, why) => Want::Follow(pid(i), why),
        Choice::Ask(list, why) => Want::Ask(list.into_iter().map(pid).collect(), why),
        Choice::Wait(why) => Want::Wait(why),
    }
}

/// Runs the table; returns the mismatches.
fn table(d: &Dirs, fault: Option<ChoiceFault>) -> Vec<String> {
    let a = row(PID_A, 1_000, &[&d.a]);
    let b = row(PID_B, 2_000, &[&d.b]);
    let lives: Vec<(&str, Vec<ServerRow>)> = vec![
        ("0 live", vec![]),
        ("1 live (A)", vec![a.clone()]),
        ("2 live (B newer, A)", vec![b.clone(), a.clone()]),
    ];
    let cwd_in_a = d.a.join("src");
    let cwds: Vec<(&str, PathBuf)> =
        vec![("cwd in A", cwd_in_a), ("cwd outside", d.outside.clone())];
    let explicits: Vec<(&str, Explicit)> = vec![
        ("none", Explicit::None),
        ("--server A", Explicit::Pid(PID_A)),
        ("--server missing", Explicit::Pid(9)),
        ("--workspace A", Explicit::Workspace(d.a.clone())),
        (
            "--workspace outside",
            Explicit::Workspace(d.outside.clone()),
        ),
    ];
    let mut bad = Vec::new();
    for (ln, live) in &lives {
        for (cn, cwd) in &cwds {
            for (en, explicit) in &explicits {
                let n = live.len();
                let inside = *cn == "cwd in A";
                let want = match explicit {
                    Explicit::Pid(PID_A) if n >= 1 => Want::Follow(PID_A, FollowWhy::ExplicitPid),
                    Explicit::Pid(p) => Want::Wait(WaitWhy::Pid(*p)),
                    Explicit::Workspace(w) if *w == d.a && n >= 1 => {
                        Want::Follow(PID_A, FollowWhy::ExplicitWorkspace)
                    }
                    Explicit::Workspace(w) => Want::Wait(WaitWhy::NoServerFor(w.clone())),
                    Explicit::None => match (n, inside) {
                        (0, _) => Want::Wait(WaitWhy::NoServer),
                        (_, true) => Want::Follow(PID_A, FollowWhy::CwdInWorkspace),
                        (1, false) => Want::Follow(PID_A, FollowWhy::OnlyServer),
                        (_, false) => Want::Ask(vec![PID_B, PID_A], AskWhy::NotUnique),
                    },
                };
                let ctx = ChoiceContext {
                    cwd: Some(cwd.clone()),
                    explicit: explicit.clone(),
                    same_workspace_as: None,
                    fault,
                };
                let got = as_want(live, choose(live, &ctx));
                if got != want {
                    bad.push(format!("{ln} · {cn} · {en}: want {want:?}, got {got:?}"));
                }
            }
        }
    }
    bad
}

#[test]
fn choice_table() {
    let d = dirs("table");
    let bad = table(&d, None);
    let _ = std::fs::remove_dir_all(&d.root);
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn planted_fault_newest_server_wins_is_caught() {
    let d = dirs("fault");
    let bad = table(&d, Some(ChoiceFault::NewestServerWins));
    let _ = std::fs::remove_dir_all(&d.root);
    assert!(
        bad.iter()
            .any(|l| l.starts_with("2 live (B newer, A) · cwd in A · none")),
        "the table passed the row 'cwd in A' with the newest server winning: {bad:?}"
    );
}

#[test]
fn nested_and_look_alike_folders() {
    let d = dirs("nested");
    let inner = d.a.join("src");
    let look_alike = d.root.join("ws_ab");
    std::fs::create_dir_all(&look_alike).unwrap_or_else(|e| panic!("{e}"));
    // A server of ws_a and one of ws_a/src: the deeper folder wins for a cwd in ws_a/src.
    let outer = row(1, 1, &[&d.a]);
    let deep = row(2, 2, &[&inner]);
    let live = vec![deep.clone(), outer.clone()];
    let ctx = |cwd: &Path| ChoiceContext {
        cwd: Some(cwd.to_path_buf()),
        ..ChoiceContext::default()
    };
    assert_eq!(
        as_want(&live, choose(&live, &ctx(&inner))),
        Want::Follow(2, FollowWhy::CwdInWorkspace)
    );
    assert_eq!(
        as_want(&live, choose(&live, &ctx(&d.a))),
        Want::Follow(1, FollowWhy::CwdInWorkspace)
    );
    // `ws_a` does not contain `ws_ab`: with two servers, the selector.
    assert_eq!(
        as_want(&live, choose(&live, &ctx(&look_alike))),
        Want::Ask(vec![2, 1], AskWhy::NotUnique)
    );
    // Two servers on the same folder (two windows of one workspace): the selector.
    let twin = row(3, 3, &[&d.a]);
    let live2 = vec![twin, outer];
    assert_eq!(
        as_want(&live2, choose(&live2, &ctx(&d.a))),
        Want::Ask(vec![3, 1], AskWhy::SeveralForCwd)
    );
    let _ = std::fs::remove_dir_all(&d.root);
}

#[test]
fn after_the_followed_server_ended_only_its_workspace_counts() {
    let d = dirs("reconnect");
    let a_folders = vec![uri(&d.a)];
    let ctx = ChoiceContext {
        cwd: Some(d.outside.clone()),
        explicit: Explicit::None,
        same_workspace_as: Some(a_folders.clone()),
        fault: None,
    };
    let b = row(PID_B, 2_000, &[&d.b]);
    // Only B runs: not followed (another workspace); the TUI waits for A.
    assert_eq!(
        as_want(
            std::slice::from_ref(&b),
            choose(std::slice::from_ref(&b), &ctx)
        ),
        Want::Wait(WaitWhy::Workspace(a_folders.clone()))
    );
    // A new server on A comes up: followed.
    let a2 = row(5000, 3_000, &[&d.a]);
    let live = vec![a2.clone(), b.clone()];
    assert_eq!(
        as_want(&live, choose(&live, &ctx)),
        Want::Follow(5000, FollowWhy::SameWorkspace)
    );
    // Two new servers on A: the selector.
    let a3 = row(5001, 4_000, &[&d.a]);
    let live = vec![a3, a2, b];
    assert_eq!(
        as_want(&live, choose(&live, &ctx)),
        Want::Ask(vec![5001, 5000], AskWhy::SeveralSameWorkspace)
    );
    // The status text names the workspace.
    let text = WaitWhy::Workspace(a_folders).text(1);
    assert!(
        text.contains("ws_a") && text.contains("1 stale record skipped"),
        "{text}"
    );
    let _ = std::fs::remove_dir_all(&d.root);
}

#[test]
fn a_server_of_another_protocol_version_is_named_while_waiting() {
    use oxilean_infoview::protocol::ServerInfo;
    use oxilean_infoview::transport::{
        DiscoveryRecord, Endpoint, ServerEntry, ServerState, StaleReason,
    };
    use oxilean_tui::servers::{other_version_note, wait_text};
    let record = DiscoveryRecord::new(
        ServerInfo::new("oxilean-lsp".to_string(), "9.0.0".to_string()),
        ServerInstance::new(777, 1),
        Vec::new(),
        Endpoint::Tcp {
            host: "127.0.0.1".to_string(),
            port: 1,
        },
    );
    let entry = ServerEntry {
        path: std::env::temp_dir().join("infoview-777.json"),
        pid: 777,
        record: Some(record),
        state: ServerState::Stale(StaleReason::OtherVersion(2)),
    };
    let entries = vec![entry];
    let note = other_version_note(&entries).unwrap_or_default();
    assert!(note.contains("pid 777 speaks protocol 2"), "{note}");
    let text = wait_text(&WaitWhy::NoServer, &entries, 1);
    assert!(
        text.contains("pid 777 speaks protocol 2") && text.contains("same release"),
        "{text}"
    );
    assert_eq!(other_version_note(&[]), None);
}
