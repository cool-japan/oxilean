//! Errors of the library crate.

use std::fmt;

/// An error of reading, checking, caching or loading the library.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LibraryError {
    /// An I/O error on a file.
    Io {
        /// The file.
        path: String,
        /// The error.
        message: String,
    },
    /// Data that does not have the shape the record document describes.
    Invalid(String),
    /// The export reader refused the export.
    Export(String),
    /// A cross-check failed.
    CrossCheck(String),
    /// A cache file whose SHA-256 is not its pin.
    PinMismatch {
        /// The file.
        file: String,
        /// The expected SHA-256 (hex).
        expected: String,
        /// The actual SHA-256 (hex).
        actual: String,
    },
    /// A cache file of another format version.
    FormatVersion {
        /// The file.
        file: String,
        /// The version found.
        found: u32,
        /// The version this build reads.
        expected: u32,
    },
    /// The kernel did not accept the export: no cache is written.
    Replay(String),
    /// A constant or module the library does not have.
    NotFound(String),
    /// An import set Lean refuses (`importModules`: a non-`module` file
    /// imported from a `module`, two modules declaring one name that
    /// neither subsumes).
    Import(String),
    /// A constant of a validated module part could not be decoded at its
    /// lookup (a defect of the decoder, or a cache file that changed under
    /// the session): the cause the layered environment keeps
    /// (`env::HeaderBase::storage_failure`) and the kernel's checker reports
    /// in place of an unknown constant; it accepts nothing over that
    /// environment from then on.
    Storage(String),
}

impl LibraryError {
    /// An I/O error on `path`.
    #[must_use]
    pub fn io(path: &str, e: &std::io::Error) -> Self {
        LibraryError::Io {
            path: path.to_string(),
            message: e.to_string(),
        }
    }
}

impl fmt::Display for LibraryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LibraryError::Io { path, message } => write!(f, "{path}: {message}"),
            LibraryError::Invalid(m) => write!(f, "invalid library data: {m}"),
            LibraryError::Export(m) => write!(f, "export: {m}"),
            LibraryError::CrossCheck(m) => write!(f, "cross-check failed: {m}"),
            LibraryError::PinMismatch {
                file,
                expected,
                actual,
            } => write!(
                f,
                "{file}: SHA-256 {actual} is not the pinned {expected}; the cache is refused"
            ),
            LibraryError::FormatVersion {
                file,
                found,
                expected,
            } => write!(
                f,
                "{file}: cache format version {found}, this build reads version {expected}; the cache is refused"
            ),
            LibraryError::Replay(m) => write!(f, "replay: {m}"),
            LibraryError::NotFound(m) => write!(f, "not found: {m}"),
            LibraryError::Import(m) => write!(f, "import failed: {m}"),
            LibraryError::Storage(m) => write!(f, "environment storage failure: {m}"),
        }
    }
}

impl std::error::Error for LibraryError {}

/// The result type of this crate.
pub type LibraryResult<T> = Result<T, LibraryError>;
