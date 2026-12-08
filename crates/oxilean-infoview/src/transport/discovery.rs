//! Discovery: every server writes its own record file into a per-user directory; a client lists
//! the records, checks which servers are alive ([`super::probe`]) and chooses one.
//!
//! # Path rules
//!
//! The directory ([`default_dir`]), first match wins:
//! 1. `$OXILEAN_INFOVIEW_DIR`, when set and not empty;
//! 2. on Unix, `$XDG_RUNTIME_DIR/oxilean` (a per-user runtime directory, mode 0700 by the
//!    XDG rules);
//! 3. on macOS, `$TMPDIR/oxilean` (macOS gives every user an own `$TMPDIR`);
//! 4. on Windows, `%LOCALAPPDATA%\oxilean`;
//! 5. `$XDG_CACHE_HOME/oxilean`, else `$HOME/.cache/oxilean`;
//! 6. otherwise none ([`default_dir`] returns `None` and the caller must name a directory).
//!
//! # Records
//!
//! One file per server: `infoview-<pid>.json` ([`record_file`]), one JSON object
//! ([`DiscoveryRecord`]) with the protocol version, the server's process id and start time, the
//! server program, the workspace folders the editor named in `initialize`, and the endpoint (a
//! TCP port on 127.0.0.1, or a Unix socket path). Any number of servers can run at once (one per
//! editor window); each one writes its record when it is ready to be followed and removes it
//! when it stops, only if the file still names that process and start time.
//!
//! A server that dies without removing its record leaves a stale record. A client recognises it
//! ([`super::probe`]: the endpoint refuses, or the handshake names another server process) and
//! skips it; it never removes a record. A starting server removes the stale records it finds
//! ([`super::probe::sweep_stale`]), so they do not pile up.
//!
//! On Unix the directory is created with mode 0700 (an existing one is set to 0700), and a
//! record file is created with mode 0600 (and set to 0600 again), as is the socket: only the
//! user can read them or connect. A record is written to a temporary name and renamed, so a
//! client never reads half a file.
//!
//! The Unix socket is `infoview-<pid>.sock` in the same directory ([`socket_path`]). A socket
//! path longer than the platform's limit (103 bytes on macOS, 107 elsewhere) is refused with an
//! `InvalidInput` error; a server then uses TCP.

#[cfg(any(test, feature = "planted-faults"))]
pub use crate::faults::RecordFault;
use crate::protocol::{Secret, ServerInfo, ServerInstance, PROTOCOL_VERSION};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// The first part of a record file's name.
pub const RECORD_PREFIX: &str = "infoview-";
/// The last part of a record file's name.
pub const RECORD_SUFFIX: &str = ".json";

/// Where a server listens.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "transport", rename_all = "snake_case")]
pub enum Endpoint {
    /// TCP on the loopback interface.
    Tcp {
        /// The host (always `127.0.0.1`).
        host: String,
        /// The port.
        port: u16,
    },
    /// A Unix domain socket.
    Unix {
        /// The socket path.
        path: PathBuf,
    },
    /// A value this program does not know: sent by a newer peer (see "Compatibility" in
    /// `PROTOCOL.md`). Never produced by this version; a receiver shows it as unknown and names
    /// the value once.
    #[serde(other)]
    Unknown,
}

impl Endpoint {
    /// How the endpoint is shown to the user (`127.0.0.1:PORT`, `unix:PATH`).
    pub fn describe(&self) -> String {
        match self {
            Endpoint::Tcp { host, port } => format!("{host}:{port}"),
            Endpoint::Unix { path } => format!("unix:{}", path.display()),
            Endpoint::Unknown => "an endpoint of a newer kind".to_string(),
        }
    }
}

/// The content of a server's record file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscoveryRecord {
    /// The protocol version the server speaks.
    pub protocol_version: u32,
    /// The server's process id.
    pub pid: u32,
    /// The server's start time in milliseconds since the Unix epoch.
    pub started_at_ms: u64,
    /// The server program.
    pub server: ServerInfo,
    /// The workspace folders the editor named in `initialize` (file URIs; `workspaceFolders`,
    /// else `rootUri`, else `rootPath`). Empty when the editor named none.
    #[serde(default)]
    pub workspace_folders: Vec<String>,
    /// Where it listens.
    pub endpoint: Endpoint,
    /// The secret a client presents in `ready` on a TCP endpoint (left out for a Unix socket,
    /// which needs none). Only the user can read the record (mode 0600); never print it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secret: Option<Secret>,
}

impl DiscoveryRecord {
    /// A record of `instance`.
    pub fn new(
        server: ServerInfo,
        instance: ServerInstance,
        workspace_folders: Vec<String>,
        endpoint: Endpoint,
    ) -> Self {
        Self {
            protocol_version: PROTOCOL_VERSION,
            pid: instance.pid,
            started_at_ms: instance.started_at_ms,
            server,
            workspace_folders,
            endpoint,
            secret: None,
        }
    }

    /// The server process the record names.
    pub fn instance(&self) -> ServerInstance {
        ServerInstance {
            pid: self.pid,
            started_at_ms: self.started_at_ms,
        }
    }
}

fn non_empty_var(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

/// The discovery directory by the path rules of the module documentation.
pub fn default_dir() -> Option<PathBuf> {
    if let Some(dir) = non_empty_var("OXILEAN_INFOVIEW_DIR") {
        return Some(dir);
    }
    if cfg!(unix) {
        if let Some(run) = non_empty_var("XDG_RUNTIME_DIR") {
            return Some(run.join("oxilean"));
        }
    }
    if cfg!(target_os = "macos") {
        if let Some(tmp) = non_empty_var("TMPDIR") {
            return Some(tmp.join("oxilean"));
        }
    }
    if cfg!(windows) {
        if let Some(local) = non_empty_var("LOCALAPPDATA") {
            return Some(local.join("oxilean"));
        }
    }
    if let Some(cache) = non_empty_var("XDG_CACHE_HOME") {
        return Some(cache.join("oxilean"));
    }
    non_empty_var("HOME").map(|h| h.join(".cache").join("oxilean"))
}

/// Makes sure `dir` is a directory only the user can open, without changing an existing one:
///
/// - a directory that does not exist is created with mode 0700 (its missing parents with the
///   default mode);
/// - an existing directory is used as it is when it is private: on Unix, no permission bit for
///   the group or others, and not a symbolic link. Any other existing path is refused with
///   [`io::ErrorKind::PermissionDenied`] (or `InvalidInput` for a path that is not a directory)
///   and an error that names it: the server never changes the mode of a directory it did not
///   create (a `--infoview-dir` that is shared, `/tmp` itself, a project directory), it refuses
///   to put its record or socket there.
pub fn ensure_private_dir(dir: &Path) -> io::Result<()> {
    match fs::symlink_metadata(dir) {
        Ok(meta) => check_private_dir(dir, &meta),
        Err(e) if e.kind() == io::ErrorKind::NotFound => create_private_dir(dir),
        Err(e) => Err(e),
    }
}

#[cfg(unix)]
fn create_private_dir(dir: &Path) -> io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    if let Some(parent) = dir.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    match fs::DirBuilder::new().mode(0o700).create(dir) {
        Ok(()) => Ok(()),
        // Created by another process in between: it must pass the same check.
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            check_private_dir(dir, &fs::symlink_metadata(dir)?)
        }
        Err(e) => Err(e),
    }
}

#[cfg(not(unix))]
fn create_private_dir(dir: &Path) -> io::Result<()> {
    fs::create_dir_all(dir)
}

fn check_private_dir(dir: &Path, meta: &fs::Metadata) -> io::Result<()> {
    if meta.file_type().is_symlink() {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!(
                "{} is a symbolic link: the discovery directory must be a private directory itself",
                dir.display()
            ),
        ));
    }
    if !meta.is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{} is not a directory", dir.display()),
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = meta.permissions().mode() & 0o777;
        if mode & 0o077 != 0 {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!(
                    "{} can be opened by other users (mode {mode:o}): the discovery record and the socket need a directory only you can open; its mode is left as it is (use another directory, or make this one private with chmod 700)",
                    dir.display()
                ),
            ));
        }
    }
    Ok(())
}

#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
}

#[cfg(not(unix))]
fn set_mode(_path: &Path, _mode: u32) -> io::Result<()> {
    Ok(())
}

/// Sets `path` to user read/write only (mode 0600 on Unix).
pub fn make_private_file(path: &Path) -> io::Result<()> {
    set_mode(path, 0o600)
}

/// The mode bits (`0o777` part) of `path` on Unix; `None` elsewhere or when it cannot be read.
pub fn mode_of(path: &Path) -> Option<u32> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::metadata(path)
            .ok()
            .map(|m| m.permissions().mode() & 0o777)
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        None
    }
}

/// The record file of process `pid` in `dir`.
pub fn record_file(dir: &Path, pid: u32) -> PathBuf {
    dir.join(format!("{RECORD_PREFIX}{pid}{RECORD_SUFFIX}"))
}

/// The process id in a record file's name (`infoview-<pid>.json`), if it is one.
pub fn pid_of_record_name(name: &str) -> Option<u32> {
    let middle = name
        .strip_prefix(RECORD_PREFIX)?
        .strip_suffix(RECORD_SUFFIX)?;
    if middle.is_empty() || !middle.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    middle.parse().ok()
}

/// Writes `record` to its file in `dir` (created if needed), atomically, readable by the user
/// only. Returns the file's path.
pub fn write_record(dir: &Path, record: &DiscoveryRecord) -> io::Result<PathBuf> {
    write_record_mode(dir, record, 0o600)
}

/// [`write_record`] with a planted fault (feature `planted-faults`).
#[cfg(any(test, feature = "planted-faults"))]
pub fn write_record_with(
    dir: &Path,
    record: &DiscoveryRecord,
    fault: Option<RecordFault>,
) -> io::Result<PathBuf> {
    let mode = if fault == Some(RecordFault::WorldReadable) {
        0o644
    } else {
        0o600
    };
    write_record_mode(dir, record, mode)
}

fn write_record_mode(dir: &Path, record: &DiscoveryRecord, mode: u32) -> io::Result<PathBuf> {
    ensure_private_dir(dir)?;
    let target = record_file(dir, record.pid);
    let temp = dir.join(format!(".{RECORD_PREFIX}{}{RECORD_SUFFIX}.tmp", record.pid));
    let text = serde_json::to_string_pretty(record).map_err(io::Error::other)?;
    {
        let mut options = fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(mode);
        }
        let mut file = options.open(&temp)?;
        file.write_all(text.as_bytes())?;
        file.flush()?;
    }
    set_mode(&temp, mode)?;
    fs::rename(&temp, &target)?;
    Ok(target)
}

/// Reads one record file.
pub fn read_record(path: &Path) -> Result<DiscoveryRecord, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
}

/// One record file found in the discovery directory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    /// The file.
    pub path: PathBuf,
    /// The process id in the file's name.
    pub pid: u32,
    /// The record, or why it could not be read.
    pub record: Result<DiscoveryRecord, String>,
}

/// Every record file in `dir` (`infoview-<pid>.json`; temporary files, sockets and other files
/// are not records), sorted by process id. A missing directory has none.
pub fn list_records(dir: &Path) -> io::Result<Vec<Listed>> {
    let entries = match fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut out = Vec::new();
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name();
        let Some(pid) = name.to_str().and_then(pid_of_record_name) else {
            continue;
        };
        let path = entry.path();
        let record = read_record(&path);
        out.push(Listed { path, pid, record });
    }
    out.sort_by_key(|l| l.pid);
    Ok(out)
}

/// Removes the record file of `instance` in `dir` if it still names that process and start
/// time. Returns whether it did.
pub fn remove_record_if_ours(dir: &Path, instance: ServerInstance) -> io::Result<bool> {
    let path = record_file(dir, instance.pid);
    match read_record(&path) {
        Ok(record) if record.instance() == instance => {
            fs::remove_file(&path)?;
            Ok(true)
        }
        Ok(_) => Ok(false),
        Err(_) if !path.exists() => Ok(false),
        Err(e) => Err(io::Error::new(io::ErrorKind::InvalidData, e)),
    }
}

/// The longest Unix socket path the platform takes, in bytes.
pub const fn max_socket_path_len() -> usize {
    if cfg!(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "freebsd"
    )) {
        103
    } else {
        107
    }
}

/// The socket path for process `pid` in `dir`; an `InvalidInput` error when it is longer than
/// [`max_socket_path_len`].
pub fn socket_path(dir: &Path, pid: u32) -> io::Result<PathBuf> {
    let path = dir.join(format!("infoview-{pid}.sock"));
    let len = path.as_os_str().len();
    if len > max_socket_path_len() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!(
                "socket path {} is {len} bytes, the limit is {}",
                path.display(),
                max_socket_path_len()
            ),
        ));
    }
    Ok(path)
}

/// The local path of a `file://` URI (percent-decoded), or `None` for another scheme.
pub fn uri_to_path(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    // `file:///path` (empty authority) or `file://localhost/path`.
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    if !rest.starts_with('/') {
        return None;
    }
    let bytes = rest.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok();
            if let Some(v) = hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    let text = String::from_utf8(out).ok()?;
    // `file:///C:/x` on Windows.
    let text = if cfg!(windows) {
        text.trim_start_matches('/').to_string()
    } else {
        text
    };
    Some(PathBuf::from(text))
}

/// A path made comparable: canonical when it exists (so `/tmp` and `/private/tmp` on macOS
/// agree), else as given.
pub fn comparable_path(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// The workspace folder `folder` (a `file://` URI or a path) as a comparable path.
pub fn folder_path(folder: &str) -> PathBuf {
    let path = uri_to_path(folder).unwrap_or_else(|| PathBuf::from(folder));
    comparable_path(&path)
}

/// How deep `path` lies inside workspace folder `folder` (the folder's number of path
/// components), or `None` when it is not inside. Compared by whole components, so `/w/a` does
/// not contain `/w/ab`.
pub fn containment_depth(folder: &str, path: &Path) -> Option<usize> {
    let f = folder_path(folder);
    let p = comparable_path(path);
    p.starts_with(&f).then(|| f.components().count())
}

/// Whether two folder lists name the same workspace (the same set of folders, compared as
/// paths; two empty lists are the same "no folder" workspace).
pub fn same_workspace(a: &[String], b: &[String]) -> bool {
    let set = |l: &[String]| {
        let mut v: Vec<PathBuf> = l.iter().map(|f| folder_path(f)).collect();
        v.sort();
        v.dedup();
        v
    };
    set(a) == set(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn an_existing_directory_is_never_chmodded_and_a_shared_one_is_refused() {
        use std::os::unix::fs::PermissionsExt;
        let base = std::env::temp_dir().join(format!("oxiv-private-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        // A new directory (and its missing parent) is made private.
        let fresh = base.join("parent").join("fresh");
        ensure_private_dir(&fresh).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(mode_of(&fresh), Some(0o700));
        ensure_private_dir(&fresh).unwrap_or_else(|e| panic!("{e}"));
        // A shared directory is refused and keeps its mode.
        let shared = base.join("shared");
        fs::create_dir_all(&shared).unwrap_or_else(|e| panic!("{e}"));
        fs::set_permissions(&shared, fs::Permissions::from_mode(0o755))
            .unwrap_or_else(|e| panic!("{e}"));
        match ensure_private_dir(&shared) {
            Err(e) => {
                assert_eq!(e.kind(), io::ErrorKind::PermissionDenied);
                assert!(e.to_string().contains("mode 755"), "{e}");
            }
            Ok(()) => panic!("a 0755 directory was accepted"),
        }
        assert_eq!(mode_of(&shared), Some(0o755));
        let record = DiscoveryRecord::new(
            ServerInfo {
                name: "t".to_string(),
                version: "0".to_string(),
            },
            ServerInstance {
                pid: 7,
                started_at_ms: 1,
            },
            vec![],
            Endpoint::Tcp {
                host: "127.0.0.1".to_string(),
                port: 1,
            },
        );
        assert!(write_record(&shared, &record).is_err());
        assert_eq!(fs::read_dir(&shared).map(|d| d.count()).unwrap_or(99), 0);
        // A group-readable one too; a private one (0700, or 0500) is used as it is.
        fs::set_permissions(&shared, fs::Permissions::from_mode(0o740))
            .unwrap_or_else(|e| panic!("{e}"));
        assert!(ensure_private_dir(&shared).is_err());
        assert_eq!(mode_of(&shared), Some(0o740));
        fs::set_permissions(&shared, fs::Permissions::from_mode(0o700))
            .unwrap_or_else(|e| panic!("{e}"));
        ensure_private_dir(&shared).unwrap_or_else(|e| panic!("{e}"));
        // A symbolic link to a private directory, and a file, are refused.
        let link = base.join("link");
        std::os::unix::fs::symlink(&fresh, &link).unwrap_or_else(|e| panic!("{e}"));
        assert!(ensure_private_dir(&link).is_err());
        let file = base.join("file");
        fs::write(&file, "x").unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            ensure_private_dir(&file).map_err(|e| e.kind()),
            Err(io::ErrorKind::InvalidInput)
        );
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn record_names_carry_a_pid() {
        assert_eq!(pid_of_record_name("infoview-42.json"), Some(42));
        assert_eq!(pid_of_record_name("infoview-endpoint.json"), None);
        assert_eq!(pid_of_record_name(".infoview-42.json.tmp"), None);
        assert_eq!(pid_of_record_name("infoview-42.sock"), None);
        assert_eq!(pid_of_record_name("infoview-.json"), None);
    }

    #[test]
    fn file_uris_decode() {
        assert_eq!(
            uri_to_path("file:///w/My%20Project"),
            Some(PathBuf::from(if cfg!(windows) {
                "w/My Project"
            } else {
                "/w/My Project"
            }))
        );
        assert_eq!(uri_to_path("https://x/y"), None);
        assert_eq!(
            uri_to_path("file:///w/100%"),
            Some(PathBuf::from(if cfg!(windows) {
                "w/100%"
            } else {
                "/w/100%"
            }))
        );
    }

    #[test]
    fn containment_is_by_components() {
        let base = std::env::temp_dir().join(format!("oxiv-contain-{}", std::process::id()));
        let a = base.join("a");
        let ab = base.join("ab");
        let deep = a.join("sub");
        for d in [&a, &ab, &deep] {
            let _ = fs::create_dir_all(d);
        }
        let uri_a = format!("file://{}", a.display());
        assert!(containment_depth(&uri_a, &deep).is_some());
        assert!(containment_depth(&uri_a, &a).is_some());
        assert_eq!(containment_depth(&uri_a, &ab), None);
        assert!(same_workspace(
            std::slice::from_ref(&uri_a),
            &[a.display().to_string()]
        ));
        assert!(same_workspace(&[], &[]));
        assert!(!same_workspace(&[uri_a], &[]));
        let _ = fs::remove_dir_all(&base);
    }
}
