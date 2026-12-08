//! G-a (step 2k), the transport part: stale discovery records never make attaching fail or
//! hang, and they are recognised (a dead endpoint; another server on the recorded endpoint; a
//! program that never speaks), skipped by clients and removed only by a starting server when
//! proven gone; record files and the directory are private. Planted faults:
//! `ProbeFault::IgnoreIdentity` (another server passes as the recorded one) and
//! `RecordFault::WorldReadable`. Every file lives below `std::env::temp_dir()`.

use oxilean_infoview::protocol::{Mode, ServerInfo, ServerInstance};
use oxilean_infoview::transport::discovery::{self, RecordFault};
use oxilean_infoview::transport::{
    listen_tcp, probe_dir, sweep_stale, write_record, ClientEvent, DiscoveryRecord, Endpoint, Hub,
    HubConfig, InfoviewClient, Listener, ProbeFault, ProbeOptions, ServerState, StaleReason,
    StreamClient,
};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The wait for `Connected` in these tests (a live hub answers at once).
const SHORT: Duration = Duration::from_millis(400);

fn info() -> ServerInfo {
    ServerInfo::new("oxilean-test".to_string(), "0.1.7".to_string())
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("oxid-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

/// A made-up server process (unique per test number).
fn instance(n: u32) -> ServerInstance {
    ServerInstance::new(3_000_000 + n, 10_000 + u64::from(n))
}

fn tcp(port: u16) -> Endpoint {
    Endpoint::Tcp {
        host: "127.0.0.1".to_string(),
        port,
    }
}

/// A hub that says it is `who`, listening on TCP.
fn live_hub(who: ServerInstance) -> (Hub, Listener) {
    let mut config = HubConfig::new(info(), Mode::Lsp);
    config.instance = Some(who);
    let (hub, _incoming) = Hub::new(config);
    let listener = listen_tcp(&hub, 0).unwrap_or_else(|e| panic!("listen: {e}"));
    (hub, listener)
}

fn record(who: ServerInstance, endpoint: Endpoint) -> DiscoveryRecord {
    DiscoveryRecord::new(info(), who, vec!["file:///w".to_string()], endpoint)
}

/// A port nobody listens on (bound, then released).
fn dead_port() -> u16 {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap_or_else(|e| panic!("{e}"));
    let port = l.local_addr().map(|a| a.port()).unwrap_or(0);
    drop(l);
    port
}

fn state_of(dir: &Path, pid: u32, opts: &ProbeOptions) -> Option<ServerState> {
    probe_dir(dir, opts)
        .unwrap_or_else(|e| panic!("{e}"))
        .into_iter()
        .find(|e| e.pid == pid)
        .map(|e| e.state)
}

/// The check of the stale cases; `Err` names what went wrong.
fn check_stale(opts: &ProbeOptions) -> Result<(), String> {
    let dir = scratch(&format!("stale-{:?}", opts.fault.is_some()));
    // 1: live.
    let (_h1, l1) = live_hub(instance(1));
    write_record(&dir, &record(instance(1), l1.endpoint().clone())).map_err(|e| e.to_string())?;
    // 2: a dead endpoint.
    write_record(&dir, &record(instance(2), tcp(dead_port()))).map_err(|e| e.to_string())?;
    // 3: another server (instance 4) listens on the endpoint recorded for instance 3.
    let (_h4, l4) = live_hub(instance(4));
    write_record(&dir, &record(instance(3), l4.endpoint().clone())).map_err(|e| e.to_string())?;
    // 5: a program that accepts and never speaks.
    let silent = std::net::TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let silent_port = silent.local_addr().map_err(|e| e.to_string())?.port();
    write_record(&dir, &record(instance(5), tcp(silent_port))).map_err(|e| e.to_string())?;

    let started = Instant::now();
    let entries = probe_dir(&dir, opts).map_err(|e| e.to_string())?;
    let took = started.elapsed();
    let mut bad = Vec::new();
    if took > SHORT * 4 {
        bad.push(format!(
            "the checks took {took:?} (in parallel they cost one wait)"
        ));
    }
    for e in &entries {
        let ok = match (e.pid - 3_000_000, &e.state) {
            (1, ServerState::Live(_)) => true,
            (2, ServerState::Stale(StaleReason::Refused(_))) => true,
            (3, ServerState::Stale(StaleReason::OtherServer { found })) => {
                *found == Some(instance(4))
            }
            (5, ServerState::Stale(StaleReason::NoConnected(_))) => true,
            _ => false,
        };
        if !ok {
            bad.push(format!("pid {}: {:?}", e.pid, e.state));
        }
    }
    // Attaching does not fail: exactly one live server, found without hanging.
    let started = Instant::now();
    match StreamClient::connect_discovered_with(&dir, opts) {
        Ok(c) => match c.recv_timeout(Duration::from_secs(2)) {
            Ok(ClientEvent::Message(oxilean_infoview::protocol::ServerMessage::Connected {
                instance: i,
                ..
            })) if i == Some(instance(1)) => {}
            other => bad.push(format!("connected to the wrong server: {other:?}")),
        },
        Err(e) => bad.push(format!("attach failed: {e}")),
    }
    if started.elapsed() > SHORT * 4 {
        bad.push(format!("attach took {:?}", started.elapsed()));
    }
    // A starting server removes the proven-stale records (2 and 3) only.
    let removed = sweep_stale(&dir, opts).map_err(|e| e.to_string())?;
    let mut removed_pids: Vec<u32> = removed
        .iter()
        .filter_map(|p| {
            p.file_name()?
                .to_str()
                .and_then(discovery::pid_of_record_name)
        })
        .map(|p| p - 3_000_000)
        .collect();
    removed_pids.sort_unstable();
    if removed_pids != vec![2, 3] {
        bad.push(format!("swept {removed_pids:?}, expected [2, 3]"));
    }
    let left: Vec<u32> = discovery::list_records(&dir)
        .map_err(|e| e.to_string())?
        .iter()
        .map(|l| l.pid - 3_000_000)
        .collect();
    if left.len() != 2 || !left.contains(&1) || !left.contains(&5) {
        bad.push(format!("left {left:?}, expected 1 and 5"));
    }
    drop(silent);
    l1.shutdown();
    l4.shutdown();
    let _ = std::fs::remove_dir_all(&dir);
    if bad.is_empty() {
        Ok(())
    } else {
        Err(bad.join("\n"))
    }
}

#[test]
fn stale_records_are_recognised_skipped_and_swept() {
    if let Err(e) = check_stale(&ProbeOptions::with_wait(SHORT)) {
        panic!("{e}");
    }
}

#[test]
fn planted_fault_ignore_identity_is_caught() {
    let opts = ProbeOptions {
        wait: SHORT,
        fault: Some(ProbeFault::IgnoreIdentity),
    };
    assert!(
        check_stale(&opts).is_err(),
        "the stale check passed with another server taken for the recorded one"
    );
}

#[test]
fn a_record_of_a_server_that_ended_is_removed_by_the_server() {
    let dir = scratch("own");
    let (hub, mut listener) = live_hub(instance(7));
    let path = listener
        .publish(&dir, &record(instance(7), listener.endpoint().clone()))
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(path.exists());
    assert!(matches!(
        state_of(&dir, instance(7).pid, &ProbeOptions::with_wait(SHORT)),
        Some(ServerState::Live(_))
    ));
    listener.shutdown();
    drop(hub);
    let gone = !path.exists();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(gone, "the record outlived its server");
}

/// The modes of a record and its directory (Unix), or `None` elsewhere.
fn modes(dir: &Path, fault: Option<RecordFault>) -> Option<(u32, u32)> {
    let path = discovery::write_record_with(dir, &record(instance(8), tcp(1)), fault)
        .unwrap_or_else(|e| panic!("{e}"));
    Some((discovery::mode_of(&path)?, discovery::mode_of(dir)?))
}

#[cfg(unix)]
#[test]
fn records_and_directory_are_private() {
    let dir = scratch("perm");
    let got = modes(&dir, None);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(got, Some((0o600, 0o700)));
}

#[cfg(unix)]
#[test]
fn planted_fault_world_readable_is_caught() {
    let dir = scratch("permfault");
    let got = modes(&dir, Some(RecordFault::WorldReadable));
    let _ = std::fs::remove_dir_all(&dir);
    assert_ne!(
        got,
        Some((0o600, 0o700)),
        "the permission check passed with a world-readable record"
    );
}
