//! [`FileSession`]: a file, its last elaboration, and re-elaboration when it changes.

use crate::flow::FlowGraphs;
use crate::protocol::{Diagnostic, Position, ServerMessage, Snapshot};
use crate::snapshot::{diagnostics, snapshot_cached};
use oxilean_elab::frontend::{elaborate_source, environment, EnvSetup, FileElab, FrontendOptions};
use std::cell::RefCell;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

/// How a session elaborates and watches.
#[derive(Clone, Debug)]
pub struct SessionOptions {
    /// The frontend options (default: continue after errors, trace tactics, info tree, timing,
    /// and term information, which the data-flow view is built from).
    pub frontend: FrontendOptions,
    /// The environment every elaboration starts from (a fresh one each time).
    pub env: EnvSetup,
    /// How long a changed file must stay unchanged before it is elaborated again.
    pub debounce: Duration,
    /// How often [`super::SessionThread`] looks at the file.
    pub poll_interval: Duration,
}

impl Default for SessionOptions {
    fn default() -> Self {
        let mut frontend = FrontendOptions::default();
        frontend.term_info = true;
        Self {
            frontend,
            env: EnvSetup::Prelude,
            debounce: Duration::from_millis(150),
            poll_interval: Duration::from_millis(100),
        }
    }
}

/// What a file looked like at one point: modification time and size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileStamp {
    /// Modification time, when the platform has one.
    pub modified: Option<SystemTime>,
    /// Size in bytes.
    pub len: u64,
}

impl FileStamp {
    /// The stamp of `path` now.
    pub fn of(path: &Path) -> io::Result<Self> {
        let meta = fs::metadata(path)?;
        Ok(Self {
            modified: meta.modified().ok(),
            len: meta.len(),
        })
    }
}

/// What [`FileSession::poll`] found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PollOutcome {
    /// Nothing changed.
    Unchanged,
    /// The file changed; it is elaborated once it has been stable for the debounce time.
    Pending,
    /// The file changed and was elaborated again (the new generation).
    Reelaborated(u64),
    /// The file could not be read (it may be in the middle of an atomic save). The last
    /// elaboration stays. Reported once per distinct message.
    Error(String),
}

/// A file and its last elaboration.
///
/// The elaboration ([`FileElab`]) holds kernel terms that are not `Send`, so a session stays on
/// the thread that made it; [`super::SessionThread`] runs one on its own thread and hands out
/// snapshots, which are plain data.
pub struct FileSession {
    path: Option<PathBuf>,
    uri: String,
    source: String,
    elab: FileElab,
    generation: u64,
    stamp: Option<FileStamp>,
    pending: Option<(FileStamp, Instant)>,
    last_error: Option<String>,
    options: SessionOptions,
    /// The flow graphs of this elaboration, built on first use and kept for every cursor.
    graphs: RefCell<FlowGraphs>,
}

fn elaborate(source: &str, options: &SessionOptions) -> FileElab {
    let (mut env, _failures) = environment(options.env);
    elaborate_source(source, &mut env, &options.frontend)
}

impl FileSession {
    /// Opens `path` and elaborates it (generation 1).
    pub fn open(path: &Path, options: SessionOptions) -> io::Result<Self> {
        let stamp = FileStamp::of(path)?;
        let source = fs::read_to_string(path)?;
        let elab = elaborate(&source, &options);
        Ok(Self {
            path: Some(path.to_path_buf()),
            uri: super::file_uri(path),
            source,
            elab,
            generation: 1,
            stamp: Some(stamp),
            pending: None,
            last_error: None,
            options,
            graphs: RefCell::new(FlowGraphs::new()),
        })
    }

    /// A session on a text that is not read from a file (an editor buffer); `uri` names it.
    /// [`FileSession::poll`] never changes it; [`FileSession::set_source`] does.
    pub fn from_source(
        uri: impl Into<String>,
        source: impl Into<String>,
        options: SessionOptions,
    ) -> Self {
        let source = source.into();
        let elab = elaborate(&source, &options);
        Self {
            path: None,
            uri: uri.into(),
            source,
            elab,
            generation: 1,
            stamp: None,
            pending: None,
            last_error: None,
            options,
            graphs: RefCell::new(FlowGraphs::new()),
        }
    }

    /// Replaces the text (an editor change) and elaborates it again at once, unless it is the
    /// same text. Returns the generation.
    pub fn set_source(&mut self, source: impl Into<String>) -> u64 {
        let source = source.into();
        if source != self.source {
            self.elab = elaborate(&source, &self.options);
            self.graphs.get_mut().clear();
            self.source = source;
            self.generation += 1;
        }
        self.generation
    }

    /// Looks at the file now (see [`FileSession::poll_at`]).
    pub fn poll(&mut self) -> PollOutcome {
        self.poll_at(Instant::now())
    }

    /// Looks at the file at time `now`: a changed modification time or size starts the debounce;
    /// once the file has kept the same stamp for the debounce time it is read, and elaborated
    /// again if its text changed.
    pub fn poll_at(&mut self, now: Instant) -> PollOutcome {
        let Some(path) = self.path.clone() else {
            return PollOutcome::Unchanged;
        };
        let stamp = match FileStamp::of(&path) {
            Ok(s) => s,
            Err(e) => return self.error(format!("{}: {e}", path.display())),
        };
        if Some(stamp) == self.stamp {
            self.pending = None;
            self.last_error = None;
            return PollOutcome::Unchanged;
        }
        match self.pending {
            Some((p, since)) if p == stamp => {
                if now.duration_since(since) < self.options.debounce {
                    return PollOutcome::Pending;
                }
            }
            _ => {
                self.pending = Some((stamp, now));
                if !self.options.debounce.is_zero() {
                    return PollOutcome::Pending;
                }
            }
        }
        let source = match fs::read_to_string(&path) {
            Ok(s) => s,
            Err(e) => return self.error(format!("{}: {e}", path.display())),
        };
        self.pending = None;
        self.stamp = Some(stamp);
        self.last_error = None;
        if source == self.source {
            return PollOutcome::Unchanged;
        }
        self.elab = elaborate(&source, &self.options);
        self.graphs.get_mut().clear();
        self.source = source;
        self.generation += 1;
        PollOutcome::Reelaborated(self.generation)
    }

    fn error(&mut self, message: String) -> PollOutcome {
        self.pending = None;
        if self.last_error.as_deref() == Some(message.as_str()) {
            return PollOutcome::Unchanged;
        }
        self.last_error = Some(message.clone());
        PollOutcome::Error(message)
    }

    /// The snapshot for the cursor at `position` (it carries times only when the frontend's
    /// `timing` option is on: with it off nothing is measured).
    /// The flow graphs are built once per elaboration and declaration; a cursor move only picks
    /// the graph and its current node ([`FileSession::flow_builds`] counts the builds).
    pub fn snapshot(&self, position: Position) -> Snapshot {
        let mut graphs = self.graphs.borrow_mut();
        snapshot_cached(
            &self.elab,
            position,
            self.options.frontend.trace_tactics,
            &mut graphs,
        )
        .for_file(self.uri.clone(), self.generation)
    }

    /// How many declaration flow analyses this session has made (over all its elaborations).
    pub fn flow_builds(&self) -> usize {
        self.graphs.borrow().builds()
    }

    /// Every diagnostic of the last elaboration.
    pub fn diagnostics(&self) -> Vec<Diagnostic> {
        diagnostics(&self.elab)
    }

    /// The `Diagnostics` message of the last elaboration.
    pub fn diagnostics_message(&self) -> ServerMessage {
        ServerMessage::Diagnostics {
            uri: self.uri.clone(),
            generation: self.generation,
            items: self.diagnostics(),
        }
    }

    /// The last elaboration.
    pub fn file(&self) -> &FileElab {
        &self.elab
    }

    /// The text of the last elaboration.
    pub fn source(&self) -> &str {
        &self.source
    }

    /// The elaboration count (from 1).
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// The file, for a session opened on one.
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// The file's URI.
    pub fn uri(&self) -> &str {
        &self.uri
    }

    /// The options.
    pub fn options(&self) -> &SessionOptions {
        &self.options
    }
}
