//! Step 2k: `oxilean-tui --list-servers` (the non-UI list of the servers) against a discovery
//! directory with one live hub and one stale record, as text and as JSON. Every file lives
//! below `std::env::temp_dir()`.

use oxilean_infoview::protocol::{Mode, ServerInfo, ServerInstance};
use oxilean_infoview::transport::{
    listen_tcp, write_record, DiscoveryRecord, Endpoint, Hub, HubConfig,
};
use std::path::PathBuf;
use std::process::Command;

fn info() -> ServerInfo {
    ServerInfo::new("oxilean-lsp".to_string(), "0.1.7".to_string())
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("oxtl-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    // Private (0700), as a server's discovery directory is.
    oxilean_infoview::transport::discovery::ensure_private_dir(&dir)
        .unwrap_or_else(|e| panic!("{e}"));
    dir
}

fn run(dir: &PathBuf, cwd: &PathBuf, json: bool) -> (bool, String, String) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_oxilean-tui"));
    cmd.arg("--list-servers")
        .arg("--infoview-dir")
        .arg(dir)
        .current_dir(cwd);
    if json {
        cmd.arg("--json");
    }
    let out = cmd.output().unwrap_or_else(|e| panic!("{e}"));
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn list_servers_shows_live_and_stale_and_the_choice() {
    let dir = scratch("dir");
    let cwd = scratch("cwd");
    let live = ServerInstance::new(3_200_001, 1_000);
    let stale = ServerInstance::new(3_200_002, 2_000);
    let mut config = HubConfig::new(info(), Mode::Lsp);
    config.instance = Some(live);
    config.editor = Some("neovim".to_string());
    let (hub, _incoming) = Hub::new(config);
    let listener = listen_tcp(&hub, 0).unwrap_or_else(|e| panic!("{e}"));
    let folders = vec!["file:///work/a".to_string()];
    write_record(
        &dir,
        &DiscoveryRecord {
            // The secret a real server puts into its record (the probe presents it on TCP).
            secret: listener.secret().cloned(),
            ..DiscoveryRecord::new(info(), live, folders.clone(), listener.endpoint().clone())
        },
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let dead = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap_or_else(|e| panic!("{e}"));
        l.local_addr().map(|a| a.port()).unwrap_or(0)
    };
    write_record(
        &dir,
        &DiscoveryRecord::new(
            info(),
            stale,
            vec!["file:///work/b".to_string()],
            Endpoint::Tcp {
                host: "127.0.0.1".to_string(),
                port: dead,
            },
        ),
    )
    .unwrap_or_else(|e| panic!("{e}"));

    let (ok, text, err) = run(&dir, &cwd, false);
    let (ok_json, json, err_json) = run(&dir, &cwd, true);
    listener.shutdown();
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&cwd);

    assert!(ok, "{err}");
    let live_line = text.lines().find(|l| l.starts_with("3200001"));
    assert!(
        live_line
            .is_some_and(|l| l.contains("live") && l.contains("/work/a") && l.contains("neovim")),
        "{text}"
    );
    let stale_line = text.lines().find(|l| l.starts_with("3200002"));
    assert!(
        stale_line.is_some_and(|l| l.contains("stale") && l.contains("endpoint refuses")),
        "{text}"
    );
    assert!(
        text.contains("attach follows pid 3200001 (/work/a): the only live server"),
        "{text}"
    );

    assert!(ok_json, "{err_json}");
    let v: serde_json::Value =
        serde_json::from_str(&json).unwrap_or_else(|e| panic!("{e}: {json}"));
    assert_eq!(v["chosen_pid"], 3_200_001, "{json}");
    assert_eq!(v["servers"].as_array().map(Vec::len), Some(2), "{json}");
}
