//! G-d (step 2k): the editor's answer to `window/showDocument` reaches the infoview client that
//! asked, and the running server's discovery record (workspace folders, instance, privacy,
//! removal on exit). Each check returns `Err(why)`; the planted fault
//! `drop_show_document_response` must make the refusal check fail.

use super::harness::{temp_dir, wait_for_discovery, Editor, WAIT};
use crate::lsp::infoview::SideChannelOptions;
use crate::lsp::server::{ServerFaults, ServerOptions};
use oxilean_infoview::protocol::{ClientMessage, Position as InfoPosition, ServerMessage};
use oxilean_infoview::transport::{list_records, ClientEvent, InfoviewClient, StreamClient};
use serde_json::json;
use std::path::Path;
use std::time::{Duration, Instant};

fn side_options(dir: &Path) -> ServerOptions {
    ServerOptions {
        side_channel: SideChannelOptions {
            enabled: true,
            dir: Some(dir.to_path_buf()),
            fault: None,
            no_file_focused: false,
        },
        faults: ServerFaults::default(),
        verbose: false,
    }
}

const TARGET: &str = "file:///gate/Target.lean";

/// Opens [`TARGET`] in the editor: `navigate` reaches the editor only for an open document or
/// a file inside a workspace folder (GK-M10).
fn open_target(editor: &mut Editor) {
    editor.open(TARGET, "theorem target_t : True := trivial\n");
}

/// The first `error` the client receives within `wait` (`None` if none comes).
fn next_error(client: &StreamClient, wait: Duration) -> Option<String> {
    let deadline = Instant::now() + wait;
    loop {
        let left = deadline.checked_duration_since(Instant::now())?;
        match client.recv_timeout(left) {
            Ok(ClientEvent::Message(ServerMessage::Error { message })) => return Some(message),
            Ok(ClientEvent::Disconnected) | Err(_) => return None,
            Ok(_) => {}
        }
    }
}

fn navigate(client: &mut StreamClient) -> Result<(), String> {
    client
        .send(&ClientMessage::Navigate {
            uri: TARGET.to_string(),
            position: InfoPosition::lsp(3, 7),
        })
        .map_err(|e| e.to_string())
}

/// How the scripted editor answers the `window/showDocument` request.
#[derive(Clone, Copy)]
enum Answer {
    /// `{"success": false}`.
    Refuse,
    /// An error response.
    Error,
    /// `{"success": true}`.
    Accept,
}

/// A `navigate`, the editor's `answer` (first a response with an unknown id, which must be
/// ignored), and what the asking client receives: an `error` naming the file and the reason
/// for a refusal or an error, nothing for an acceptance.
fn check_answer(
    options: ServerOptions,
    dir: &Path,
    answer: Answer,
    wait: Duration,
) -> Result<(), String> {
    let mut editor = Editor::start(options);
    if !wait_for_discovery(dir) {
        return Err("no discovery record".to_string());
    }
    open_target(&mut editor);
    let mut client = StreamClient::connect_discovered(dir).map_err(|e| e.to_string())?;
    navigate(&mut client)?;
    let request = editor
        .wait_for(WAIT, |m| m["method"] == "window/showDocument")
        .ok_or("no showDocument request")?;
    let id = request["id"].clone();
    // A response nobody asked for: ignored (a line in the verbose log), no error to anyone.
    editor.respond(json!(987_654), json!({"success": false}));
    match answer {
        Answer::Refuse => editor.respond(id, json!({"success": false})),
        Answer::Error => editor.respond_error(id, -32603, "no such window"),
        Answer::Accept => editor.respond(id, json!({"success": true})),
    }
    let got = next_error(&client, wait);
    let result = match (answer, got) {
        (Answer::Accept, None) => Ok(()),
        (Answer::Accept, Some(e)) => {
            Err(format!("an accepted showDocument produced an error: {e}"))
        }
        (_, None) => Err("the refusal did not reach the client".to_string()),
        (Answer::Refuse, Some(e)) if e.contains("Target.lean") && e.contains("success: false") => {
            Ok(())
        }
        (Answer::Error, Some(e)) if e.contains("Target.lean") && e.contains("no such window") => {
            Ok(())
        }
        (_, Some(e)) => Err(format!(
            "the error does not name the file and the reason: {e}"
        )),
    };
    drop(client);
    editor.finish()?;
    result
}

#[test]
fn refused_show_document_reaches_the_client_as_error() {
    let dir = temp_dir("refused");
    let result = check_answer(side_options(&dir), &dir, Answer::Refuse, WAIT);
    let _ = std::fs::remove_dir_all(&dir);
    if let Err(e) = result {
        panic!("{e}");
    }
}

#[test]
fn error_answer_to_show_document_reaches_the_client() {
    let dir = temp_dir("errshow");
    let result = check_answer(side_options(&dir), &dir, Answer::Error, WAIT);
    let _ = std::fs::remove_dir_all(&dir);
    if let Err(e) = result {
        panic!("{e}");
    }
}

#[test]
fn accepted_show_document_and_unknown_ids_send_nothing() {
    let dir = temp_dir("accepted");
    let result = check_answer(
        side_options(&dir),
        &dir,
        Answer::Accept,
        Duration::from_millis(800),
    );
    let _ = std::fs::remove_dir_all(&dir);
    if let Err(e) = result {
        panic!("{e}");
    }
}

#[test]
fn planted_fault_dropped_response_is_caught() {
    let dir = temp_dir("dropresp");
    let mut options = side_options(&dir);
    options.faults.drop_show_document_response = true;
    let result = check_answer(options, &dir, Answer::Refuse, Duration::from_secs(3));
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        result.is_err(),
        "the refusal check passed with the editor's response dropped"
    );
}

/// An editor without `window.showDocument.support`: no request, an `error` at once.
#[test]
fn editor_without_show_document_support_gets_no_request() {
    let dir = temp_dir("nosupport");
    let mut editor = Editor::start_with_capabilities(side_options(&dir), json!({}));
    assert!(wait_for_discovery(&dir), "no discovery record");
    open_target(&mut editor);
    let mut client = StreamClient::connect_discovered(&dir).unwrap_or_else(|e| panic!("{e}"));
    navigate(&mut client).unwrap_or_else(|e| panic!("{e}"));
    let got = next_error(&client, WAIT);
    let request = editor.wait_for(Duration::from_millis(500), |m| {
        m["method"] == "window/showDocument"
    });
    let _ = std::fs::remove_dir_all(&dir);
    assert!(request.is_none(), "{request:?}");
    let got = got.unwrap_or_default();
    assert!(
        got.contains("Target.lean") && got.contains("showDocument support"),
        "{got}"
    );
    drop(client);
    if let Err(e) = editor.finish() {
        panic!("{e}");
    }
}

/// The record of a running server: written after `initialize` with the editor's workspace
/// folders and this server's instance, private (0600 in a 0700 directory on Unix), named after
/// the process, and gone after `exit`.
#[test]
fn discovery_record_names_workspace_and_goes_on_exit() {
    let dir = temp_dir("record");
    let options = side_options(&dir);
    let capabilities = Editor::default_capabilities();
    let editor = Editor::start_with_capabilities_and_root(
        options,
        capabilities,
        json!([{"uri": "file:///work/a", "name": "a"}]),
    );
    assert!(wait_for_discovery(&dir), "no discovery record");
    let records = list_records(&dir).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(records.len(), 1, "{records:?}");
    let listed = &records[0];
    assert_eq!(listed.pid, std::process::id());
    let record = listed.record.clone().unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(record.workspace_folders, vec!["file:///work/a".to_string()]);
    let client = StreamClient::connect_discovered(&dir).unwrap_or_else(|e| panic!("{e}"));
    let first = client.recv_timeout(WAIT);
    match first {
        Ok(ClientEvent::Message(ServerMessage::Connected {
            instance,
            workspace_folders,
            ..
        })) => {
            assert_eq!(instance, Some(record.instance()));
            assert_eq!(workspace_folders, record.workspace_folders);
        }
        other => panic!("{other:?}"),
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |p: &Path| std::fs::metadata(p).map_or(0, |m| m.permissions().mode() & 0o777);
        assert_eq!(mode(&listed.path), 0o600);
        assert_eq!(mode(&dir), 0o700);
    }
    drop(client);
    let finished = editor.finish();
    let left = list_records(&dir).unwrap_or_default();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(finished.is_ok(), "{finished:?}");
    assert!(left.is_empty(), "the record stayed after exit: {left:?}");
}
