//! Helpers shared by the integration tests.
#![allow(dead_code)]

use oxilean_syntax::name::{Name, NameComponent};
use std::path::PathBuf;
use std::process::Command;

/// Environment variable naming the real Lean binary (see the crate documentation).
pub const ENV_LEAN_BIN: &str = "OXILEAN_LEAN_BIN";

/// Real Lean as every record of this crate is made: without native backtraces
/// (`LEAN_BACKTRACE=0`). A panic of a command stands in Lean's answer (`stderrAsMessages`,
/// `Lean/CoreM.lean`), and the addresses of its backtrace change from run to run.
pub fn lean_command(lean: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut command = Command::new(lean);
    command.env("LEAN_BACKTRACE", "0");
    command
}

/// The value of `var` for an **ignored** gate: a gate that is run (`--ignored`) without the
/// variable it needs fails, so a missing variable is never mistaken for a pass (W8 leftovers,
/// L2). Tests that are not ignored print `skipped: …` and pass instead.
pub fn required_var(var: &str) -> std::ffi::OsString {
    match std::env::var_os(var) {
        Some(value) if !value.is_empty() => value,
        _ => panic!("{var} is not set: this ignored gate needs it (see the crate documentation)"),
    }
}

/// The UTF-8 bytes of a string in lower-case hexadecimal (`hex` of the Lean fixture drivers).
pub fn hex(text: &str) -> String {
    text.bytes().map(|b| format!("{b:02x}")).collect()
}

/// The inverse of [`hex`], with the reason when the text is not hexadecimal UTF-8.
pub fn try_decode_hex(hex: &str) -> Result<String, String> {
    if !hex.len().is_multiple_of(2) {
        return Err(format!("odd number of hex digits in {hex:?}"));
    }
    let bytes = (0..hex.len() / 2)
        .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16))
        .collect::<Result<Vec<u8>, _>>()
        .map_err(|e| format!("bad hex {hex:?}: {e}"))?;
    String::from_utf8(bytes).map_err(|e| format!("not UTF-8: {hex:?}: {e}"))
}

/// Decodes lower-case hexadecimal UTF-8 bytes into a string (panics on bad input).
pub fn decode_hex(hex: &str) -> String {
    try_decode_hex(hex).unwrap_or_else(|e| panic!("{e}"))
}

/// The structural encoding of a name used by the fixtures (`-`, or `s<hex>` / `n<decimal>`
/// components from the root separated by `/`), the inverse of [`decode_name`].
pub fn encode_name(name: &Name) -> String {
    if name.is_anonymous() {
        return "-".to_owned();
    }
    name.components()
        .iter()
        .map(|c| match c {
            NameComponent::Str(s) => format!("s{}", hex(s)),
            NameComponent::Num(n) => format!("n{n}"),
        })
        .collect::<Vec<_>>()
        .join("/")
}

/// Decodes the structural encoding of a name used by the fixtures: `-` is the anonymous name,
/// otherwise components from the root separated by `/`, `s<hex>` for a string component and
/// `n<decimal>` for a numeric one.
pub fn decode_name(text: &str) -> Name {
    if text == "-" {
        return Name::anonymous();
    }
    text.split('/').fold(Name::anonymous(), |acc, part| {
        if let Some(hex) = part.strip_prefix('s') {
            Name::mk_str(&acc, &decode_hex(hex))
        } else if let Some(digits) = part.strip_prefix('n') {
            Name::mk_num(&acc, digits.parse().expect("numeric component"))
        } else {
            panic!("bad component {part:?} in encoded name {text:?}")
        }
    })
}

/// The directory `tests/fixtures` of this crate.
pub fn fixtures_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
}

/// Runs the Lean binary named by `OXILEAN_LEAN_BIN` on a file of `tests/fixtures` and returns its
/// standard output; `None` when the variable is not set.
pub fn run_lean_on_fixture(file_name: &str) -> Option<String> {
    let lean = std::env::var_os(ENV_LEAN_BIN)?;
    let output = lean_command(lean)
        .arg(file_name)
        .current_dir(fixtures_dir())
        .output()
        .expect("the Lean binary named by OXILEAN_LEAN_BIN can be started");
    assert!(
        output.status.success(),
        "Lean failed on {file_name}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    Some(String::from_utf8(output.stdout).expect("Lean prints UTF-8"))
}

/// Runs the Lean binary `lean` on a file of `tests/fixtures`, whatever its exit code: returns
/// what it printed (standard output, then standard error) and the exit code.
pub fn run_lean_any_exit(lean: &std::ffi::OsStr, file_name: &str) -> (String, i32) {
    let output = lean_command(lean)
        .arg(file_name)
        .current_dir(fixtures_dir())
        .output()
        .expect("the Lean binary named by OXILEAN_LEAN_BIN can be started");
    let mut text = String::from_utf8(output.stdout).expect("Lean prints UTF-8");
    text.push_str(&String::from_utf8(output.stderr).expect("Lean prints UTF-8"));
    (text, output.status.code().unwrap_or(-1))
}

/// Whether the `Debug` form of a state gap's cause is rule E's `UserCodeInForce` for an
/// attribute among `attrs` (directly, or carried into an importer as `ImportedSummaryPartial`):
/// step S4i. The fixtures written before rule E (aliases, mappings) apply attributes whose row in
/// the door table is `R` (`combinator_parenthesizer`, `code_action_provider`): Lean runs code the
/// attribute stores, so the state from there on is a named gap; the trees after it are still
/// compared with Lean's.
pub fn is_rule_e_attribute_gap(cause: &str, attrs: &[&str]) -> bool {
    cause.contains("UserCodeInForce")
        && attrs
            .iter()
            .any(|a| cause.contains(&format!("Attribute {{ attr: `{a},")))
}
