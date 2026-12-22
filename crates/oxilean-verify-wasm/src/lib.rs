//! # oxilean-verify-wasm — *Kernel in a Tab*
//!
//! WebAssembly bindings for the independent OxiLean Lean 4 proof checker. This
//! crate exists **only** to run [`oxilean-verify`](../oxilean_verify/index.html)
//! in a browser tab: a page reads a dropped `.export`/`.ndjson` file in slices,
//! pushes each slice as a text chunk, and receives one verdict per declaration
//! through a JS callback — verified / unsupported / rejected, the three buckets
//! of the engineering brief (§7), kept strictly separate.
//!
//! ## The dependency closure *is* the product (brief §8.3)
//!
//! A reviewer auditing this shim audits its whole runtime closure, and that
//! closure is exactly:
//!
//! * `oxilean-kernel` — the trusted computing base (zero external deps, no `unsafe`),
//! * `oxilean-export` — the lean4export NDJSON reader + replay,
//! * `oxilean-verify` — the reusable streaming engine that drives the two above,
//! * `wasm-bindgen` + `js-sys` — JS glue codegen and the callback bridge.
//!
//! Nothing else. `wasm-bindgen` is **not** feature-gated here: this crate has no
//! non-wasm build, so dead-code elimination can never strip the `#[wasm_bindgen]`
//! exports — the 0.1.2 "DCE ate the crate" regression class is structurally
//! impossible for this artifact.
//!
//! ## The engine path is identical to native
//!
//! [`VerifySession::finish`] drives the engine of the native CLI,
//! [`oxilean_verify::engine::verify_stream_inspect_with`], over a `Cursor` of
//! the accumulated file bytes exactly the way the native CLI drives it over a
//! file, so a declaration's verdict is byte-for-byte the same on both (timing
//! aside). Nothing is uploaded: the bytes never leave the WebAssembly linear
//! memory in the page.
//!
//! ## The strength it states
//!
//! The page's input is a file written by LeanExport (Lean's bundled
//! `bin/leanexport` or lean4export), which shares terms by `Expr.eqv`. So the
//! session states [`Sharing::Eqv`] ([`PAGE_SHARING`]): the records of the
//! constants the kernel makes itself (recursors, constructors, quotient
//! primitives) are held against the kernel's own constants up to binder names
//! and infos, as Lean's own replay compares them, and as the native CLI does
//! by default (`--sharing eqv`). The kernel still installs its own constants,
//! never the record's. The session does not depend on the engine's default:
//! it states the strength.
//!
//! ## Two limits the native tool does not have
//!
//! The kernel is recursive: a reduction nested inside another, and every
//! level of a term it walks, holds a frame of the native stack. The native
//! tool runs on a thread whose stack it chooses (512 MiB). Here the stack is
//! the host's — about a megabyte in a browser — and it can be neither
//! enlarged nor measured; running out of it is an exception thrown through
//! the module, not a verdict. So this build gives the kernel two limits
//! ([`reduction_nesting_limit`], [`term_depth_limit`]), sized to that stack,
//! and a declaration that needs more is reported as **unsupported**, by
//! name: `resource limit exceeded: reduction depth or step limit`,
//! `resource limit exceeded: term depth`. Both are deterministic — they
//! depend on the terms, not on how much stack happened to be free — and
//! neither is ever a rejection. Below the limits the verdicts are the
//! native tool's.

#![forbid(unsafe_code)]
#![deny(missing_docs)]
#![warn(clippy::all)]

use std::io::Cursor;

use js_sys::Function;
use wasm_bindgen::prelude::*;

use oxilean_export::{Limits, Sharing};
use oxilean_verify::engine::verify_stream_inspect_with;
use oxilean_verify::{
    render_report, DeclEvent, EnvironmentPins, FileReport, InputMeta, ReportAccumulator, Summary,
    Verdict, VerifyError, VerifyOptions,
};

/// The strength at which the page holds the records of the constants the
/// kernel makes itself: [`Sharing::Eqv`], the strength of a file LeanExport
/// writes and of Lean's own replay (see the crate documentation).
pub const PAGE_SHARING: Sharing = Sharing::Eqv;

/// The build-time size of the checker itself, in kilobytes of gzipped wasm.
///
/// This is filled in at **copy time** by the demo's build script (it reads the
/// gzipped `.wasm` and writes the number into the page badge). The constant here
/// is the source of truth the JS badge falls back to when a fresher value is not
/// injected; it exists so the "kernel: N KB wasm" line is never invented.
///
/// It is deliberately *not* baked from the wasm itself (a module cannot know its
/// own compressed size before it exists); the demo overrides it. See
/// [`kernel_kb_placeholder`].
const KERNEL_KB_PLACEHOLDER: u32 = 0;

/// How many reductions the kernel may nest inside one another in this build
/// (`oxilean_kernel::fuel::set_reduction_nesting_limit`).
///
/// Measured under node 26 (V8, whose stack is 984 KB by default, as in
/// Chrome): a level of nested reduction takes 0.80 KB of the engine's stack,
/// so 256 levels take about 205 KB. Lean core `Init` and the Mathlib slice
/// of the README replay with the verdicts of the native tool under a limit
/// of 64; what goes deeper is evaluation by structural recursion (a `decide`
/// proof recursing more than about 250 times).
const REDUCTION_NESTING_LIMIT: u32 = 256;

/// How deep a term may be in this build
/// (`oxilean_kernel::fuel::set_term_depth_limit`).
///
/// Measured as above: comparing two terms takes 0.86 KB of the engine's
/// stack per level, so 512 levels take about 440 KB; with the 205 KB of
/// [`REDUCTION_NESTING_LIMIT`] and what the page itself uses, two thirds of
/// the 984 KB. Lean core `Init` of v4.32.0-rc1 needs between 256 and 512
/// levels (three of its declarations are over a limit of 256, none over
/// 512); of v4.37.0-rc1 one theorem is over 512 and one more depends on it
/// (67,290 of 67,292 verified). The Mathlib slice needs less than 512.
const TERM_DEPTH_LIMIT: u32 = 512;

// The term-depth limit is only enforced by a kernel built to track the depth
// of its terms; a wasm32 build of this crate without it must not compile.
#[cfg(target_arch = "wasm32")]
const _: () = assert!(oxilean_kernel::fuel::TERM_DEPTH_TRACKED);

/// Which resource-limit preset a [`VerifySession`] runs with.
///
/// Presets map to [`oxilean_export::Limits`]. The default is the small,
/// untrusted-input budget — correct for a browser eating a dropped file. The
/// corpus preset raises the materialization budget for large, trusted exports.
#[wasm_bindgen]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LimitsPreset {
    /// The small untrusted-input budget ([`Limits::default`]): the right default
    /// for a file a stranger dropped into the page.
    Default = 0,
    /// The whole-corpus budget ([`Limits::corpus`]) for large trusted exports.
    Corpus = 1,
}

impl LimitsPreset {
    fn to_limits(self) -> Limits {
        match self {
            LimitsPreset::Default => Limits::default(),
            LimitsPreset::Corpus => Limits::corpus(),
        }
    }

    /// The deterministic per-declaration resource budget (units of kernel
    /// work) for this preset — a declaration exceeding it lands in
    /// the *unsupported* bucket with the named
    /// [`oxilean_export::RESOURCE_LIMIT`] feature, so one declaration can
    /// never OOM the tab.
    fn decl_fuel(self) -> Option<u64> {
        match self {
            LimitsPreset::Default => Some(oxilean_export::DEFAULT_DECL_FUEL),
            LimitsPreset::Corpus => Some(oxilean_export::CORPUS_DECL_FUEL),
        }
    }
}

/// A streaming verify session.
///
/// Lifecycle, matching how the page reads a `File`:
///
/// 1. [`VerifySession::new`] with a [`LimitsPreset`].
/// 2. [`VerifySession::push_chunk`] repeatedly — one call per slice the page
///    reads from the dropped file. Chunks are appended in order; the engine is
///    not run yet (it needs the whole stream to resolve back-references in the
///    lean4export index tables).
/// 3. [`VerifySession::finish`] with a per-declaration JS callback. This runs the
///    real engine ([`oxilean_verify::engine::verify_stream_inspect_with`] at
///    [`PAGE_SHARING`]) over the accumulated bytes,
///    invoking the callback once per declaration in file order, then returns the
///    summary + pins as a JSON string.
///
/// A session is single-shot: after [`finish`](VerifySession::finish) it should be
/// dropped. Pushing more chunks after finishing simply appends to bytes that are
/// no longer consulted.
#[wasm_bindgen]
pub struct VerifySession {
    bytes: Vec<u8>,
    limits: Limits,
    per_decl_fuel: Option<u64>,
}

/// A single declaration verdict handed to JS.
///
/// This is the shape the per-decl callback receives (as a plain object via
/// wasm-bindgen). The three buckets are kept distinct: `verdict` is exactly one
/// of `"verified"`, `"unsupported"`, or `"rejected"`, and `rejected` is the
/// alarm — never summed with `unsupported`.
#[wasm_bindgen]
#[derive(Debug, Clone)]
pub struct DeclVerdict {
    name: String,
    kind: String,
    verdict: String,
    detail: String,
    micros: f64,
    index: usize,
}

#[wasm_bindgen]
impl DeclVerdict {
    /// The declaration's fully-qualified name.
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn name(&self) -> String {
        self.name.clone()
    }

    /// The declaration kind label (`"axiom"`, `"def"`, `"thm"`, ...).
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn kind(&self) -> String {
        self.kind.clone()
    }

    /// The verdict bucket: `"verified"`, `"unsupported"`, or `"rejected"`.
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn verdict(&self) -> String {
        self.verdict.clone()
    }

    /// For `unsupported`, the named missing feature; for `rejected`, the reason;
    /// empty for `verified`.
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn detail(&self) -> String {
        self.detail.clone()
    }

    /// Microseconds spent checking this declaration (only meaningful for
    /// `verified`; `0` otherwise). Returned as `f64` because JS numbers are
    /// doubles — the value fits exactly for any realistic per-decl time.
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn micros(&self) -> f64 {
        self.micros
    }

    /// Milliseconds spent checking this declaration, as a float (convenience for
    /// the demo's right-aligned `N.N ms` column).
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn ms(&self) -> f64 {
        self.micros / 1000.0
    }

    /// The 0-based index of this declaration in file order.
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn index(&self) -> usize {
        self.index
    }
}

/// The final three-bucket summary returned by [`VerifySession::finish`].
#[wasm_bindgen]
#[derive(Debug, Clone)]
pub struct VerifySummary {
    verified: usize,
    unsupported: usize,
    rejected: usize,
    total: usize,
    wall_ms: f64,
    pins_json: String,
}

#[wasm_bindgen]
impl VerifySummary {
    /// Declarations verified (checked and a proof).
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn verified(&self) -> usize {
        self.verified
    }

    /// Declarations deferred as unsupported (a named feature is missing).
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn unsupported(&self) -> usize {
        self.unsupported
    }

    /// Declarations rejected — the alarm bucket. Never summed with
    /// `unsupported`.
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn rejected(&self) -> usize {
        self.rejected
    }

    /// Total declarations seen.
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn total(&self) -> usize {
        self.total
    }

    /// Wall time for the whole file, in milliseconds (float).
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn wall_ms(&self) -> f64 {
        self.wall_ms
    }

    /// The deterministic JSON report as a string: `tool`, `pins`, `input`,
    /// `totals`, `unsupported_features`, `rejected`. Identical in shape to the
    /// native CLI's `--json` output (timing masked to whole ms). The demo can
    /// display or offer this for download — it is produced entirely in the page,
    /// so nothing is uploaded.
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn pins_json(&self) -> String {
        self.pins_json.clone()
    }
}

#[wasm_bindgen]
impl VerifySession {
    /// Create a new session with the given resource-limit preset.
    #[wasm_bindgen(constructor)]
    #[must_use]
    pub fn new(preset: LimitsPreset) -> VerifySession {
        VerifySession {
            bytes: Vec::new(),
            limits: preset.to_limits(),
            per_decl_fuel: preset.decl_fuel(),
        }
    }

    /// Append one text chunk (a slice of the dropped file) to the session.
    ///
    /// The page reads the `File` in slices and calls this once per slice, in
    /// order. Chunks are concatenated verbatim; verification runs only on
    /// [`finish`](VerifySession::finish).
    pub fn push_chunk(&mut self, chunk: &str) {
        self.bytes.extend_from_slice(chunk.as_bytes());
    }

    /// Append one raw byte chunk (a `Uint8Array` slice of the file) to the
    /// session. Preferred over [`push_chunk`](VerifySession::push_chunk) when the
    /// page reads the file as bytes rather than decoded text, so the exact file
    /// fingerprint is preserved.
    pub fn push_bytes(&mut self, chunk: &[u8]) {
        self.bytes.extend_from_slice(chunk);
    }

    /// The number of bytes pushed so far.
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn byte_len(&self) -> usize {
        self.bytes.len()
    }

    /// The lowercase-hex SHA-256 fingerprint of everything pushed so far.
    ///
    /// Computed client-side (in the page's WebAssembly memory) so the demo can
    /// show the exact file fingerprint under the "0 bytes uploaded" claim — the
    /// bytes never leave the machine.
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn sha256(&self) -> String {
        oxilean_verify::sha256::hex_digest(&self.bytes)
    }

    /// Run the verifier over everything pushed, streaming one verdict per
    /// declaration to `on_decl`, and return the summary + pins JSON.
    ///
    /// `on_decl` is a JS function called once per declaration, in file order,
    /// with a single [`DeclVerdict`] argument. It is invoked synchronously from
    /// inside the engine; to keep the UI live the page should let the whole
    /// `finish` run inside a worker, or slice the work — but the engine itself
    /// runs to completion here.
    ///
    /// # Errors
    /// Returns a JS error string (via `Err`) when the file cannot be read to
    /// completion: broken JSON, a lean4export spec violation, or the
    /// materialization budget being exceeded. This is **"the file is broken"**,
    /// distinct from any per-declaration `rejected` verdict — do not show it in
    /// the rejected bucket.
    #[wasm_bindgen]
    pub fn finish(&self, on_decl: &Function, path: &str) -> Result<VerifySummary, JsError> {
        let mut acc = ReportAccumulator::new(false);
        let this = JsValue::NULL;

        // The callback records into the accumulator (for the JSON report) and
        // hands a plain DeclVerdict object to JS for live rendering. A callback
        // error from JS cannot abort the engine (its signature is infallible);
        // we swallow the JS-side call result deliberately — a rendering failure
        // in the page must not corrupt the verdict stream.
        let mut on_event = |event: &DeclEvent| {
            acc.record(event);
            let verdict = decl_verdict_from_event(event);
            let _ = on_decl.call1(&this, &JsValue::from(verdict));
        };

        let report = self
            .run_engine(&mut on_event)
            .map_err(|e| JsError::new(&format!("{e}")))?;

        let summary = report.summary;
        let pins_json = render_pins_json(&report.pins, path, &self.bytes, &summary, &acc);

        Ok(VerifySummary {
            verified: summary.verified,
            unsupported: summary.unsupported,
            rejected: summary.rejected,
            total: summary.total,
            wall_ms: summary.wall_micros as f64 / 1000.0,
            pins_json,
        })
    }
}

impl VerifySession {
    /// The engine call of [`VerifySession::finish`], without the JS surface:
    /// the kernel's two limits of this build, the session's options, and the
    /// strength [`PAGE_SHARING`], over everything pushed. Plain Rust, so the
    /// native tests run the page's own call.
    ///
    /// # Errors
    /// As [`oxilean_verify::verify_stream`]: the file cannot be read to the end.
    fn run_engine(&self, on_event: &mut dyn FnMut(&DeclEvent)) -> Result<FileReport, VerifyError> {
        // The stack here is the host's: give the kernel the two limits that
        // keep it within that stack (see the crate documentation). They are
        // the thread's, and this module has one thread.
        oxilean_kernel::fuel::set_reduction_nesting_limit(Some(REDUCTION_NESTING_LIMIT));
        oxilean_kernel::fuel::set_term_depth_limit(Some(TERM_DEPTH_LIMIT));

        let options = VerifyOptions {
            limits: self.limits,
            fail_fast: false,
            per_decl_fuel: self.per_decl_fuel,
            // No wall-clock deadline in the browser: on wasm32 the monotonic
            // clock is a meaningless tick counter (see kernel `wall_clock`), so
            // the deterministic node budgets are the real per-declaration bound.
            per_decl_time_budget: None,
        };

        let cursor = Cursor::new(self.bytes.clone());
        verify_stream_inspect_with(
            cursor,
            oxilean_verify::VERSION,
            options,
            PAGE_SHARING,
            |_decl, event| on_event(event),
        )
    }
}

/// Build the deterministic JSON report string from the file report + input.
fn render_pins_json(
    pins: &EnvironmentPins,
    path: &str,
    bytes: &[u8],
    summary: &Summary,
    acc: &ReportAccumulator,
) -> String {
    let input = InputMeta {
        path: path.to_string(),
        sha256: Some(oxilean_verify::sha256::hex_digest(bytes)),
        size_bytes: Some(bytes.len() as u64),
    };
    render_report(pins, &input, summary, acc)
}

/// Map a streamed [`DeclEvent`] to the JS-facing [`DeclVerdict`].
fn decl_verdict_from_event(event: &DeclEvent) -> DeclVerdict {
    let (verdict, detail, micros) = match &event.verdict {
        Verdict::Verified { micros } => ("verified", String::new(), *micros as f64),
        Verdict::Unsupported { feature } => ("unsupported", (*feature).to_string(), 0.0),
        Verdict::Rejected { reason } => ("rejected", reason.clone(), 0.0),
    };
    DeclVerdict {
        name: event.name.clone(),
        kind: event.kind.to_string(),
        verdict: verdict.to_string(),
        detail,
        micros,
        index: event.index,
    }
}

/// How many reductions the kernel may nest inside one another in this build;
/// a declaration that needs more is `unsupported`
/// (`resource limit exceeded: reduction depth or step limit`).
#[wasm_bindgen]
#[must_use]
pub fn reduction_nesting_limit() -> u32 {
    REDUCTION_NESTING_LIMIT
}

/// How deep a term may be in this build; a declaration with a deeper one, or
/// that builds one, is `unsupported` (`resource limit exceeded: term depth`).
#[wasm_bindgen]
#[must_use]
pub fn term_depth_limit() -> u32 {
    TERM_DEPTH_LIMIT
}

/// The provenance pins as a JSON string, without needing a file: the build-time
/// pins only (tool name/version, lean4export commit, Lean toolchain, reader
/// format version). Lets the demo show the pins in the badge/footer before any
/// file is dropped.
#[wasm_bindgen]
#[must_use]
pub fn build_pins_json() -> String {
    let pins = EnvironmentPins::without_meta(oxilean_verify::VERSION);
    let mut out = String::new();
    out.push('{');
    push_json_field(&mut out, "tool_name", pins.tool_name, true);
    push_json_field(&mut out, "tool_version", pins.tool_version, false);
    push_json_field(
        &mut out,
        "lean4export_commit",
        pins.lean4export_commit,
        false,
    );
    push_json_field(&mut out, "lean_toolchain", pins.lean_toolchain, false);
    push_json_field(
        &mut out,
        "reader_format_version",
        pins.reader_format_version,
        false,
    );
    out.push('}');
    out
}

fn push_json_field(out: &mut String, key: &str, value: &str, first: bool) {
    if !first {
        out.push(',');
    }
    out.push('"');
    out.push_str(key);
    out.push_str("\":\"");
    // Values here are build-time constants (no control chars / quotes), but
    // escape defensively so the output is always valid JSON.
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            _ => out.push(ch),
        }
    }
    out.push('"');
}

/// This tool's version string (`CARGO_PKG_VERSION` of `oxilean-verify`).
#[wasm_bindgen]
#[must_use]
pub fn verify_version() -> String {
    oxilean_verify::VERSION.to_string()
}

/// The `lean4export` git commit this checker's reader is pinned to.
#[wasm_bindgen]
#[must_use]
pub fn lean4export_commit() -> String {
    oxilean_verify::LEAN4EXPORT_COMMIT.to_string()
}

/// The Lean toolchain version this checker's reader is pinned to.
#[wasm_bindgen]
#[must_use]
pub fn lean_toolchain() -> String {
    oxilean_verify::LEAN_TOOLCHAIN.to_string()
}

/// The NDJSON format version this checker's reader targets.
#[wasm_bindgen]
#[must_use]
pub fn ndjson_format_version() -> String {
    oxilean_verify::NDJSON_FORMAT_VERSION.to_string()
}

/// The built-in placeholder for the badge's "kernel: N KB wasm" figure. The demo
/// overrides this with the real gzipped size measured at copy time; this exists
/// so the number is never invented in the JS.
#[wasm_bindgen]
#[must_use]
pub fn kernel_kb_placeholder() -> u32 {
    KERNEL_KB_PLACEHOLDER
}

#[cfg(test)]
mod tests {
    //! Native tests of the *boundary* logic — the verdict→JS mapping and the
    //! JSON builders. The wasm-bindgen ABI itself cannot run natively here (no
    //! JS runtime in CI), but everything between the engine and the JS surface
    //! is plain Rust and is exercised here, and so is the page's own engine call
    //! (`VerifySession::run_engine`, at `PAGE_SHARING`) on a committed fixture.
    //! The engine path proper (`verify_stream_inspect_with` + `render_report`)
    //! has its own coverage in `oxilean-verify` and is proven byte-identical to
    //! this crate's use of it by `scripts/gate-determinism.sh`.

    use super::*;

    #[test]
    fn verdict_mapping_covers_all_three_buckets() {
        let verified = DeclEvent {
            name: "A".to_string(),
            kind: "def",
            verdict: Verdict::Verified { micros: 1234 },
            index: 0,
            accepted_at_limit: None,
        };
        let v = decl_verdict_from_event(&verified);
        assert_eq!(v.verdict, "verified");
        assert_eq!(v.detail, "");
        assert!((v.micros - 1234.0).abs() < f64::EPSILON);
        assert!((v.ms() - 1.234).abs() < 1e-9);

        let unsupported = DeclEvent {
            name: "B".to_string(),
            kind: "thm",
            verdict: Verdict::Unsupported {
                feature: "quotient replay",
            },
            index: 1,
            accepted_at_limit: None,
        };
        let u = decl_verdict_from_event(&unsupported);
        assert_eq!(u.verdict, "unsupported");
        assert_eq!(u.detail, "quotient replay");
        assert_eq!(u.micros, 0.0);

        let rejected = DeclEvent {
            name: "C".to_string(),
            kind: "def",
            verdict: Verdict::Rejected {
                reason: "type mismatch".to_string(),
            },
            index: 2,
            accepted_at_limit: None,
        };
        let r = decl_verdict_from_event(&rejected);
        assert_eq!(r.verdict, "rejected");
        assert_eq!(r.detail, "type mismatch");
        assert_eq!(r.micros, 0.0);
    }

    #[test]
    fn build_pins_json_is_valid_and_carries_the_pins() {
        let json = build_pins_json();
        assert!(json.starts_with('{') && json.ends_with('}'));
        assert!(json.contains("\"tool_name\":\"oxilean-verify\""));
        assert!(json.contains("\"lean4export_commit\":\""));
        assert!(json.contains("\"lean_toolchain\":\""));
        assert!(json.contains("\"reader_format_version\":\""));
    }

    #[test]
    fn render_pins_json_includes_input_fingerprint_and_totals() {
        let pins = EnvironmentPins::without_meta(oxilean_verify::VERSION);
        let summary = Summary {
            verified: 2,
            unsupported: 1,
            rejected: 0,
            total: 3,
            wall_micros: 4_200,
        };
        let mut acc = ReportAccumulator::new(false);
        acc.record(&DeclEvent {
            name: "Only".to_string(),
            kind: "thm",
            verdict: Verdict::Unsupported { feature: "nested" },
            index: 0,
            accepted_at_limit: None,
        });
        let bytes = b"some export bytes";
        let json = render_pins_json(&pins, "sample.ndjson", bytes, &summary, &acc);
        // The report carries the client-side fingerprint (proves "0 bytes uploaded"
        // is computed locally) and the exact byte length.
        let expected_sha = oxilean_verify::sha256::hex_digest(bytes);
        assert!(json.contains(&expected_sha));
        assert!(json.contains("\"size_bytes\": 17"));
        assert!(json.contains("\"verified\": 2"));
        assert!(json.contains("\"unsupported\": 1"));
        assert!(json.contains("\"rejected\": 0"));
        assert!(json.contains("\"path\": \"sample.ndjson\""));
    }

    #[test]
    fn limits_preset_maps_to_the_reader_budgets() {
        assert_eq!(
            LimitsPreset::Default.to_limits().materialize_budget,
            Limits::default().materialize_budget
        );
        assert_eq!(
            LimitsPreset::Corpus.to_limits().materialize_budget,
            Limits::corpus().materialize_budget
        );
    }

    /// The committed fixture `QuotPartialApp` (written by lean4export): its
    /// `Quot` record names an arrow binder after another eqv-equal occurrence,
    /// so it verifies in full at `Expr.eqv` and loses 27 declarations at
    /// `Expr.equal`.
    fn quot_partial_app() -> Vec<u8> {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/lean4export/QuotPartialApp.ndjson");
        std::fs::read(&path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
    }

    /// Run `f` on a thread with a large stack (the native test thread's
    /// default stack is small; the page's limits bound the depth anyway).
    fn on_a_large_stack<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
        std::thread::Builder::new()
            .stack_size(256 * 1024 * 1024)
            .spawn(f)
            .unwrap_or_else(|e| panic!("cannot start the test thread: {e}"))
            .join()
            .unwrap_or_else(|_| panic!("the test thread panicked"))
    }

    #[test]
    fn the_page_verifies_a_leanexport_file_at_eqv() {
        assert_eq!(PAGE_SHARING, Sharing::Eqv);
        let (summary, events) = on_a_large_stack(|| {
            let mut session = VerifySession::new(LimitsPreset::Default);
            session.push_bytes(&quot_partial_app());
            let mut events = 0usize;
            let report = session
                .run_engine(&mut |_event: &DeclEvent| events += 1)
                .unwrap_or_else(|e| panic!("the fixture is readable: {e}"));
            (report.summary, events)
        });
        assert_eq!(
            (summary.verified, summary.unsupported, summary.rejected),
            (66, 0, 0)
        );
        assert_eq!(events, 66);
    }

    /// What the page answers for a file of the caller's, verdict by verdict:
    /// the page's own engine call with its two stack limits. The term depth
    /// limit is in force only when the kernel tracks the depth, which a
    /// native build does with `--features oxilean-kernel/term-depth`; the
    /// test says which it was. `OXILEAN_PAGE_EXPORTS` lists the exports,
    /// separated by `:`; `OXILEAN_PAGE_OUT` is a directory that receives
    /// `<stem>.tsv` (name, kind, verdict, limit reached) for each.
    #[test]
    #[ignore = "needs export files: OXILEAN_PAGE_EXPORTS and OXILEAN_PAGE_OUT"]
    fn page_verdicts_by_name() {
        let var = |v: &str| std::env::var(v).unwrap_or_else(|_| panic!("{v} is not set"));
        let out_dir = std::path::PathBuf::from(var("OXILEAN_PAGE_OUT"));
        std::fs::create_dir_all(&out_dir).unwrap_or_else(|e| panic!("{out_dir:?}: {e}"));
        for path in var("OXILEAN_PAGE_EXPORTS")
            .split(':')
            .map(std::path::PathBuf::from)
        {
            let stem = path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"));
            let (summary, text, at_limit) = on_a_large_stack(move || {
                let mut session = VerifySession::new(LimitsPreset::Corpus);
                session.push_bytes(&bytes);
                drop(bytes);
                let (mut text, mut at_limit) = (String::new(), 0usize);
                let report = session
                    .run_engine(&mut |event: &DeclEvent| {
                        let v = decl_verdict_from_event(event);
                        at_limit += usize::from(event.accepted_at_limit.is_some());
                        text.push_str(&format!(
                            "{}\t{}\t{}\t{}\t{}\n",
                            v.name,
                            v.kind,
                            v.verdict,
                            v.detail,
                            event.accepted_at_limit.unwrap_or("-")
                        ));
                    })
                    .unwrap_or_else(|e| panic!("the export is readable: {e}"));
                (report.summary, text, at_limit)
            });
            std::fs::write(out_dir.join(format!("{stem}.tsv")), text)
                .unwrap_or_else(|e| panic!("{stem}: {e}"));
            eprintln!(
                "PAGE {stem}: verified {} unsupported {} rejected {} total {}; accepted at a \
                 limit {at_limit}; term depth tracked: {}",
                summary.verified,
                summary.unsupported,
                summary.rejected,
                summary.total,
                oxilean_kernel::fuel::TERM_DEPTH_TRACKED
            );
        }
    }

    #[test]
    fn the_same_file_at_equal_is_held_to_its_binder_names() {
        // What the page answered before it stated its strength (the engine's
        // `verify_stream` was fixed at `Sharing::Equal`).
        let summary = on_a_large_stack(|| {
            let options = VerifyOptions {
                limits: LimitsPreset::Default.to_limits(),
                fail_fast: false,
                per_decl_fuel: LimitsPreset::Default.decl_fuel(),
                per_decl_time_budget: None,
            };
            verify_stream_inspect_with(
                Cursor::new(quot_partial_app()),
                oxilean_verify::VERSION,
                options,
                Sharing::Equal,
                |_decl, _event| {},
            )
            .unwrap_or_else(|e| panic!("the fixture is readable: {e}"))
            .summary
        });
        assert_eq!(
            (summary.verified, summary.unsupported, summary.rejected),
            (39, 0, 27)
        );
    }
}
