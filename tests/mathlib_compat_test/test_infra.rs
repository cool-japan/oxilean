//! Test infrastructure: parsing helpers and the location of the checkout.

use std::path::Path;

use super::corpus::{parse_outcome, ParseOutcome};

/// Whether `src` (already normalized) is one declaration the parser accepts
/// to the end of the input.
pub(super) fn try_parse_decl(src: &str) -> bool {
    parse_outcome(src) == ParseOutcome::Ok
}

/// Like [`try_parse_decl`], with the reason on failure.
pub(super) fn try_parse_decl_err(src: &str) -> Result<(), String> {
    match parse_outcome(src) {
        ParseOutcome::Ok => Ok(()),
        ParseOutcome::Trailing { token, .. } => {
            Err(format!("leftover token after the declaration: {token}"))
        }
        ParseOutcome::Error { message, .. } => Err(message),
    }
}

/// Mathlib4 root directory. Set via `MATHLIB4_ROOT` env var or `.env.mathlib` file.
pub(super) fn mathlib4_root() -> Option<String> {
    if let Ok(val) = std::env::var("MATHLIB4_ROOT") {
        if !val.is_empty() {
            return Some(val);
        }
    }
    let env_file = Path::new(env!("CARGO_MANIFEST_DIR")).join(".env.mathlib");
    if let Ok(content) = std::fs::read_to_string(&env_file) {
        for line in content.lines() {
            let line = line.trim();
            if line.starts_with('#') || line.is_empty() {
                continue;
            }
            if let Some(val) = line.strip_prefix("MATHLIB4_ROOT=") {
                let val = val.trim();
                if !val.is_empty() {
                    return Some(val.to_string());
                }
            }
        }
    }
    None
}
