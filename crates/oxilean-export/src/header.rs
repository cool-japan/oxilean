//! The pins of the exporter this crate is written against, and the header
//! check.
//!
//! Since Lean v4.37 the exporter ships with Lean itself: the toolchain has
//! `bin/leanexport`, built from `src/lean/LeanExport.lean` and
//! `src/lean/LeanExport/{Basic,Parse}.lean` of the Lean repository at the
//! toolchain's commit, and it writes lean4export NDJSON format 3.1.0 with the
//! header `{"meta":{"exporter":{"name":"lean4export","version":"3.1.0"},
//! "format":{"version":"3.1.0"},"lean":{"githash":…,"version":…}}}`. The
//! pins below are that toolchain's (Lean v4.37.0-rc1). Earlier releases of
//! this crate were pinned to the external lean4export repository at commit
//! `3de59f10` with Lean v4.32.0-rc1.
//!
//! The reader accepts every format-3 file, whatever produced it (exports of
//! other Lean versions are read and checked the same way). [`check_header`]
//! says whether a file's header is the pinned one; the replay gate and
//! `oxilean-verify --require-pinned-header` make that a requirement.

use crate::model::Meta;

/// The exporter name the pinned exporter writes into the header.
pub const EXPORTER_NAME: &str = "lean4export";

/// The exporter version the pinned exporter writes into the header.
pub const EXPORTER_VERSION: &str = "3.1.0";

/// The NDJSON format version this reader targets (and the writer writes).
pub const NDJSON_FORMAT_VERSION: &str = "3.1.0";

/// The required NDJSON format major version.
pub const NDJSON_FORMAT_MAJOR: u32 = 3;

/// The Lean version of the pinned toolchain, as the header writes it.
pub const LEAN_VERSION: &str = "4.37.0-rc1";

/// The Lean toolchain this crate is pinned to (its release tag).
pub const LEAN_TOOLCHAIN: &str = "v4.37.0-rc1";

/// The git commit of the pinned Lean toolchain, as the header writes it. The
/// exporter is part of Lean's repository at this commit.
pub const LEAN_GITHASH: &str = "0b77e12952ad39077d80d8bd6b66d601f225c321";

/// The commit of the exporter's sources: the exporter is bundled with Lean,
/// so this is [`LEAN_GITHASH`]. (The name is kept from the releases that
/// pinned the external lean4export repository.)
pub const LEAN4EXPORT_COMMIT: &str = LEAN_GITHASH;

/// One header field that differs from the pin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeaderMismatch {
    /// The field (`exporter.name`, `exporter.version`, `format.version`,
    /// `lean.version`, `lean.githash`).
    pub field: &'static str,
    /// The pinned value.
    pub expected: &'static str,
    /// The file's value.
    pub found: String,
}

impl std::fmt::Display for HeaderMismatch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}: file has {:?}, pinned {:?}",
            self.field, self.found, self.expected
        )
    }
}

/// Compare a file's header with the pins: an empty list means the file was
/// written by the pinned exporter of the pinned Lean.
#[must_use]
pub fn check_header(meta: &Meta) -> Vec<HeaderMismatch> {
    let fields: [(&'static str, &'static str, &str); 5] = [
        ("exporter.name", EXPORTER_NAME, &meta.exporter_name),
        ("exporter.version", EXPORTER_VERSION, &meta.exporter_version),
        (
            "format.version",
            NDJSON_FORMAT_VERSION,
            &meta.format_version,
        ),
        ("lean.version", LEAN_VERSION, &meta.lean_version),
        ("lean.githash", LEAN_GITHASH, &meta.lean_githash),
    ];
    fields
        .into_iter()
        .filter(|(_, expected, found)| expected != found)
        .map(|(field, expected, found)| HeaderMismatch {
            field,
            expected,
            found: found.to_string(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meta(version: &str, githash: &str) -> Meta {
        Meta {
            exporter_name: "lean4export".to_string(),
            exporter_version: "3.1.0".to_string(),
            lean_githash: githash.to_string(),
            lean_version: version.to_string(),
            format_version: "3.1.0".to_string(),
        }
    }

    #[test]
    fn pinned_header_has_no_mismatch() {
        assert!(check_header(&meta(LEAN_VERSION, LEAN_GITHASH)).is_empty());
    }

    #[test]
    fn other_lean_is_named() {
        let m = check_header(&meta(
            "4.32.0-rc1",
            "b4812ae53eea93439ad5dce5a5c26591c31cb697",
        ));
        let fields: Vec<&str> = m.iter().map(|x| x.field).collect();
        assert_eq!(fields, vec!["lean.version", "lean.githash"]);
    }
}
