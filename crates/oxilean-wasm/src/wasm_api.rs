//! WASM API bindings for JavaScript/TypeScript
use serde::Serialize;
use wasm_bindgen::prelude::*;

use crate::api::OxiLean;
use crate::incremental::{
    incremental_check, DiagnosticInfo, IncrementalCache, IncrementalCheckResult,
};

/// TypeScript shapes of the objects the exports below return, written into the
/// generated `oxilean_wasm.d.ts` (the npm package's type declarations).
///
/// They mirror the serde shapes of `types.rs`, `incremental::DiagnosticInfo`
/// and `IncrementalSummary`; keep them in sync. serde-wasm-bindgen writes a
/// `None` field as a property whose value is `undefined`, hence
/// `T | undefined`.
#[wasm_bindgen(typescript_custom_section)]
const TS_RESULT_TYPES: &'static str = r#"
/** Result of `check` and `checkSource`. */
export interface CheckResult {
    /** `false` only when the source has parse errors. */
    success: boolean;
    declarations: DeclInfo[];
    /** Parse errors. */
    errors: ErrorInfo[];
    /** Declarations that parsed but did not elaborate, or that the kernel rejected. */
    warnings: WarningInfo[];
}

export interface DeclInfo {
    name: string;
    kind: DeclKind;
    ty: string;
}

export type DeclKind =
    | "theorem"
    | "definition"
    | "axiom"
    | "inductive"
    | "structure"
    | "class"
    | "instance"
    | { other: string };

export interface ErrorInfo {
    message: string;
    line: number | undefined;
    column: number | undefined;
    source: string | undefined;
}

export interface WarningInfo {
    message: string;
    line: number | undefined;
    column: number | undefined;
}

/** Result of `repl`. */
export interface ReplResult {
    output: string;
    goals: GoalInfo[];
    success: boolean;
    error: string | undefined;
}

export interface GoalInfo {
    tag: string;
    hypotheses: HypInfo[];
    target: string;
}

export interface HypInfo {
    name: string;
    ty: string;
}

export interface CompletionItem {
    label: string;
    kind: CompletionKind;
    detail: string | undefined;
    documentation: string | undefined;
}

export type CompletionKind =
    | "keyword"
    | "function"
    | "theorem"
    | "definition"
    | "variable"
    | "tactic"
    | "snippet";

/** Result of `checkIncremental`. */
export interface IncrementalSummary {
    diagnostics: DiagnosticInfo[];
    recheck_count: number;
    cache_hit_count: number;
}

export interface DiagnosticInfo {
    name: string;
    message: string;
    /** 0 = hint, 1 = info, 2 = warning, 3 = error */
    severity: number;
}
"#;

/// Serialisable summary returned to JavaScript from `checkIncremental`.
#[derive(Debug, Serialize)]
struct IncrementalSummary {
    diagnostics: Vec<DiagnosticInfo>,
    recheck_count: usize,
    cache_hit_count: usize,
}

/// OxiLean WASM instance for JavaScript
#[wasm_bindgen]
pub struct WasmOxiLean {
    inner: OxiLean,
    /// Incremental type-check cache, persisted across calls to `checkIncremental`
    incremental_cache: Option<IncrementalCache>,
}

impl Default for WasmOxiLean {
    fn default() -> Self {
        Self::new()
    }
}

#[wasm_bindgen]
impl WasmOxiLean {
    /// Create a new OxiLean instance
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        WasmOxiLean {
            inner: OxiLean::new(),
            incremental_cache: None,
        }
    }

    /// Check OxiLean source code through the elaboration frontend: every
    /// declaration is parsed, elaborated and kernel-checked in the prelude
    /// environment, each seeing the ones before it.
    /// Returns a `CheckResult` object.
    #[wasm_bindgen(unchecked_return_type = "CheckResult")]
    pub fn check(&mut self, source: &str) -> Result<JsValue, JsError> {
        let result = self.inner.check(source);
        serde_wasm_bindgen::to_value(&result).map_err(|e| JsError::new(&e.to_string()))
    }

    /// Execute a REPL command
    /// Returns a `ReplResult` object
    #[wasm_bindgen(unchecked_return_type = "ReplResult")]
    pub fn repl(&mut self, input: &str) -> Result<JsValue, JsError> {
        let result = self.inner.repl(input);
        serde_wasm_bindgen::to_value(&result).map_err(|e| JsError::new(&e.to_string()))
    }

    /// Get completions at a position
    /// Returns an array of `CompletionItem` objects
    #[wasm_bindgen(unchecked_return_type = "CompletionItem[]")]
    pub fn completions(&self, source: &str, line: u32, col: u32) -> Result<JsValue, JsError> {
        let result = self.inner.completions(source, line, col);
        serde_wasm_bindgen::to_value(&result).map_err(|e| JsError::new(&e.to_string()))
    }

    /// Get hover info at a position
    /// Returns a string, or `undefined` when there is none
    #[wasm_bindgen(js_name = "hoverInfo")]
    pub fn hover_info(&self, source: &str, line: u32, col: u32) -> Option<String> {
        self.inner.hover_info(source, line, col)
    }

    /// Format OxiLean source code
    #[wasm_bindgen]
    pub fn format(&self, source: &str) -> Result<String, JsError> {
        self.inner
            .format(source)
            .map_err(|e| JsError::new(&e.to_string()))
    }

    /// Get session ID
    #[wasm_bindgen(js_name = "sessionId", getter)]
    pub fn session_id(&self) -> String {
        self.inner.session_id().to_string()
    }

    /// Get REPL history
    #[wasm_bindgen(unchecked_return_type = "string[]")]
    pub fn history(&self) -> Result<JsValue, JsError> {
        serde_wasm_bindgen::to_value(self.inner.history()).map_err(|e| JsError::new(&e.to_string()))
    }

    /// Clear REPL history
    #[wasm_bindgen(js_name = "clearHistory")]
    pub fn clear_history(&mut self) {
        self.inner.clear_history();
    }

    /// Get OxiLean version
    #[wasm_bindgen]
    pub fn version() -> String {
        OxiLean::version().to_string()
    }

    /// Incrementally type-check `source`, reusing cached results for
    /// unchanged declarations.
    ///
    /// The internal cache is updated in-place so that successive calls for
    /// nearby edits are as efficient as possible.
    ///
    /// Returns an `IncrementalSummary` object:
    /// ```json
    /// {
    ///   "diagnostics": [{ "name": "...", "message": "...", "severity": 2 }],
    ///   "recheck_count": 1,
    ///   "cache_hit_count": 3
    /// }
    /// ```
    #[wasm_bindgen(
        js_name = "checkIncremental",
        unchecked_return_type = "IncrementalSummary"
    )]
    pub fn check_incremental(&mut self, source: &str) -> Result<JsValue, JsError> {
        let old_cache = self.incremental_cache.take();
        let result: IncrementalCheckResult = incremental_check(source, old_cache);

        // Persist the updated cache for the next call
        self.incremental_cache = Some(result.cache.clone());

        // Build a serialisable summary (omit the full cache from the JS return
        // value — it is an internal implementation detail)
        let summary = IncrementalSummary {
            diagnostics: result.diagnostics,
            recheck_count: result.recheck_count,
            cache_hit_count: result.cache_hit_count,
        };

        serde_wasm_bindgen::to_value(&summary).map_err(|e| JsError::new(&e.to_string()))
    }
}

/// Quick check source without creating an instance
/// Returns a `CheckResult` object
#[wasm_bindgen(js_name = "checkSource", unchecked_return_type = "CheckResult")]
pub fn check_source(source: &str) -> Result<JsValue, JsError> {
    let result = crate::api::check_source(source);
    serde_wasm_bindgen::to_value(&result).map_err(|e| JsError::new(&e.to_string()))
}

/// Get OxiLean version
#[wasm_bindgen(js_name = "getVersion")]
pub fn get_version() -> String {
    crate::api::version().to_string()
}
