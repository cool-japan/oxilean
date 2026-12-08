//! Main API for OxiLean WASM bindings
#![allow(dead_code)]
#![allow(clippy::too_many_arguments)]

use crate::error::WasmResult;
use crate::types::*;
use oxilean_elab::frontend::{
    self, accepted, command_label, declare, diagnostic_sentence, elaborate_term, status_sentence,
    DiagnosticCause, EnvSetup, FrontendDiagnostic, FrontendOptions, TermResult,
};
use oxilean_elab::DeclElabError;
use oxilean_kernel::Environment;
use oxilean_parse::{print_decl, print_expr, AliasNames, Decl, Located, Parser};

/// Main OxiLean WASM interface
pub struct OxiLean {
    session_id: String,
    history: Vec<String>,
    /// The REPL's environment: the prelude, then every declaration the REPL accepted (made at
    /// the first REPL input).
    repl_env: Option<Environment>,
}

impl OxiLean {
    /// Create a new OxiLean instance
    pub fn new() -> Self {
        OxiLean {
            session_id: generate_session_id(),
            history: Vec::new(),
            repl_env: None,
        }
    }

    /// The REPL's environment, made from the prelude on first use.
    fn repl_env(&mut self) -> &mut Environment {
        self.repl_env
            .get_or_insert_with(|| frontend::environment(EnvSetup::Prelude).0)
    }

    /// Check an OxiLean source string and return results.
    ///
    /// Every command is parsed, elaborated and kernel-checked by the frontend
    /// ([`oxilean_elab::frontend::elaborate_source`]) in the prelude environment, each
    /// declaration seeing the ones before it. A parse error is an error and makes `success`
    /// false; a declaration that does not elaborate, or that the kernel rejects, is reported in
    /// `warnings`. This check does not promise verification (it fails on parse errors only), so
    /// admitted proofs are shown and do not fail it: Lean's warning for the user's `sorry`
    /// (`declaration uses \`sorry\``) and OxiLean's own for a tactic proof the kernel did not
    /// check (`unverified proof: …`, OxiLean's tactics build no proof terms yet) are reported in
    /// `warnings` too. Every error and warning carries its position (1-based line, 1-based column
    /// counted in UTF-16 code units, as JavaScript strings count).
    pub fn check(&mut self, source: &str) -> CheckResult {
        let (mut env, _) = frontend::environment(EnvSetup::Prelude);
        self.check_in(source, &mut env, &FrontendOptions::default())
    }

    /// [`OxiLean::check`] in a given environment and with given frontend options.
    pub fn check_in(
        &mut self,
        source: &str,
        env: &mut Environment,
        opts: &FrontendOptions,
    ) -> CheckResult {
        if source.trim().is_empty() {
            return CheckResult {
                success: true,
                declarations: vec![],
                errors: vec![],
                warnings: vec![],
            };
        }
        let file = frontend::elaborate_source(source, env, opts);
        let mut declarations: Vec<DeclInfo> = Vec::new();
        let mut errors: Vec<ErrorInfo> = Vec::new();
        let mut warnings: Vec<WarningInfo> = Vec::new();
        for diag in &file.diagnostics {
            if let DiagnosticCause::Parse(e) = &diag.cause {
                errors.push(ErrorInfo {
                    message: e.to_string(),
                    line: Some(diag.range.start.line + 1),
                    column: Some(diag.range.start.character + 1),
                    source: Some("parser".to_string()),
                });
            }
        }
        for (index, decl) in file.decls.iter().enumerate() {
            // Non-declaration commands (Import, Open, Variable, etc.) are ignored. The kind and
            // name are those of the declaration inside its attributes and modifiers; an
            // `example` and an anonymous `instance` have no name (the frontend's `None`: the
            // parser's internal key `_example_N` is on no surface).
            let surface = oxilean_elab::frontend::inner_decl(&decl.surface);
            let Some(mut info) = decl_info_from_parse(surface) else {
                continue;
            };
            if decl.name.is_none() {
                info.name = String::new();
            }
            if surface.is_example() {
                info.kind = DeclKind::Other("example".to_string());
            }
            let admitted_cause = |d: &FrontendDiagnostic| {
                matches!(
                    d.cause,
                    DiagnosticCause::UsesSorry(_)
                        | DiagnosticCause::Unverified(_)
                        | DiagnosticCause::Unimplemented(_)
                )
            };
            for d in file
                .diagnostics
                .iter()
                .filter(|d| d.decl == Some(index) && admitted_cause(d))
            {
                let message = match &d.cause {
                    DiagnosticCause::Unverified(e) => format!("unverified proof: {e}"),
                    DiagnosticCause::Unimplemented(e) => format!("unimplemented: {e}"),
                    _ => d.message.clone(),
                };
                warnings.push(warning_at(message, d));
            }
            let diag = file
                .diagnostics
                .iter()
                .find(|d| d.decl == Some(index) && !admitted_cause(d));
            match (&decl.ty, diag) {
                (Some(ty), None) => declarations.push(DeclInfo {
                    name: info.name,
                    kind: info.kind,
                    ty: lean_text(env, ty),
                }),
                (Some(ty), Some(diag)) => {
                    // Elaborated, but rejected by the kernel or with a failed proof (added with
                    // the proof admitted): the elaborated type, and a warning named after the
                    // diagnostic's cause.
                    declarations.push(DeclInfo {
                        name: info.name,
                        kind: info.kind,
                        ty: lean_text(env, ty),
                    });
                    let stage = match &diag.cause {
                        DiagnosticCause::Tactic(_) => "tactic",
                        DiagnosticCause::Elaboration(_) => "elaboration",
                        _ => "kernel",
                    };
                    warnings.push(warning_at(
                        format!("{stage} warning: {}", diag.message),
                        diag,
                    ));
                }
                (None, diag) => {
                    // Use the parse-level type info and record elaboration warning
                    declarations.push(info);
                    if let Some(diag) = diag {
                        if let DiagnosticCause::Elaboration(e) = &diag.cause {
                            warnings.push(warning_at(format_elab_error(e), diag));
                        }
                    }
                }
            }
        }
        let success = errors.is_empty();
        CheckResult {
            success,
            declarations,
            errors,
            warnings,
        }
    }

    /// Execute a REPL command. Everything is elaborated by the frontend
    /// ([`oxilean_elab::frontend`]) in the REPL's environment (the prelude and the declarations
    /// accepted so far):
    ///
    /// - `#check e`: `e : T` with the elaborated type; a term OxiLean cannot elaborate gives
    ///   `success: false` and the reason ("not elaborated: …" or the error), never the input as
    ///   its own type;
    /// - `#eval e`: the weak head normal form of the elaborated `e` (the kernel's reducer, no
    ///   unfolding of definitions);
    /// - a declaration: each command with the frontend's status; `success` only when every
    ///   command was accepted (and it is then in the environment).
    pub fn repl(&mut self, input: &str) -> ReplResult {
        self.history.push(input.to_string());
        let trimmed = input.trim();
        let term_result = |output: String, result: TermResult| match result {
            TermResult::Elaborated { .. } => ReplResult {
                output,
                goals: vec![],
                success: true,
                error: None,
            },
            TermResult::NotElaborated(why) => ReplResult {
                output: String::new(),
                goals: vec![],
                success: false,
                error: Some(why),
            },
        };
        if let Some(expr_str) = trimmed.strip_prefix("#check ") {
            let env = self.repl_env();
            let result = elaborate_term(expr_str, env);
            let output = match &result {
                TermResult::Elaborated { ty, .. } => {
                    format!("{} : {}", expr_str.trim(), lean_text(env, ty))
                }
                TermResult::NotElaborated(_) => String::new(),
            };
            term_result(output, result)
        } else if trimmed == "#help" {
            ReplResult {
                output: "#check <expr>  -- check type\n#eval <expr>   -- evaluate (weak head normal form)\n<declaration>  -- elaborate and add it".to_string(),
                goals: vec![],
                success: true,
                error: None,
            }
        } else if let Some(expr) = trimmed.strip_prefix("#eval ") {
            let env = self.repl_env();
            let result = elaborate_term(expr, env);
            let output = match &result {
                TermResult::Elaborated { value, .. } => {
                    let nf = oxilean_kernel::Reducer::new().whnf(value);
                    lean_text(env, &nf)
                }
                TermResult::NotElaborated(_) => String::new(),
            };
            term_result(output, result)
        } else if !trimmed.is_empty() {
            let env = self.repl_env();
            let file = declare(trimmed, env);
            let mut lines = Vec::new();
            let mut problems = Vec::new();
            for d in &file.diagnostics {
                if matches!(d.cause, DiagnosticCause::Parse(_)) {
                    problems.push(diagnostic_sentence(d));
                }
            }
            for (index, decl) in file.decls.iter().enumerate() {
                let line = format!("{}: {}", command_label(decl), status_sentence(&file, index));
                if !accepted(decl.status) {
                    problems.push(line.clone());
                }
                lines.push(line);
            }
            let success = problems.is_empty() && !file.decls.is_empty();
            ReplResult {
                output: lines.join("\n"),
                goals: vec![],
                success,
                error: (!problems.is_empty()).then(|| problems.join("\n")),
            }
        } else {
            ReplResult {
                output: String::new(),
                goals: vec![],
                success: true,
                error: None,
            }
        }
    }

    /// Get completions at a position in source
    pub fn completions(&self, source: &str, _line: u32, _col: u32) -> Vec<CompletionItem> {
        // Start with the hardcoded keyword/tactic list
        let mut items = base_keyword_completions();

        // Also collect names from parsing the current source
        if !source.trim().is_empty() {
            let mut errs = Vec::new();
            let decls = parse_source_recovering(source, &mut errs);
            for located in &decls {
                if let Some(name) = decl_name(&located.value) {
                    let kind = completion_kind_for_decl(&located.value);
                    items.push(CompletionItem {
                        label: name.clone(),
                        kind,
                        detail: Some("defined in source".to_string()),
                        documentation: None,
                    });
                }
            }
        }

        items
    }

    /// Hover info at a position (0-based line, UTF-16 column): the declaration there, as the
    /// frontend elaborated it in the prelude environment: `name : type` with the elaborated
    /// type, or `name : not elaborated: …` (the frontend's reason) when it was not elaborated.
    pub fn hover_info(&self, source: &str, line: u32, col: u32) -> Option<String> {
        if source.trim().is_empty() {
            return None;
        }
        let (mut env, _) = frontend::environment(EnvSetup::Prelude);
        let mut opts = FrontendOptions::default();
        opts.info_tree = false;
        opts.timing = false;
        opts.trace_tactics = false;
        let file = frontend::elaborate_source(source, &mut env, &opts);
        let byte = file
            .positions
            .lsp_to_byte(oxilean_parse::LspPosition::new(line, col));
        let (index, decl) = file.decls_at_byte(byte).last()?;
        let name = decl.name.clone().unwrap_or_else(|| command_label(decl));
        Some(match &decl.ty {
            Some(ty) if accepted(decl.status) => format!("{name} : {}", lean_text(&env, ty)),
            _ => format!("{name} : {}", status_sentence(&file, index)),
        })
    }

    /// Format OxiLean source code
    pub fn format(&self, source: &str) -> WasmResult<String> {
        if source.trim().is_empty() {
            return Ok(source.to_string());
        }

        // Parse the source; if any decls succeed, pretty-print them
        let mut errs = Vec::new();
        let decls = parse_source_recovering(source, &mut errs);

        if decls.is_empty() {
            // Parse failed entirely — return original source unchanged
            return Ok(source.to_string());
        }

        // Re-print each declaration
        let formatted: Vec<String> = decls
            .iter()
            .map(|located| print_decl(&located.value))
            .collect();
        Ok(formatted.join("\n\n"))
    }

    /// Get session ID
    pub fn session_id(&self) -> &str {
        &self.session_id
    }

    /// Get REPL history
    pub fn history(&self) -> &[String] {
        &self.history
    }

    /// Clear history
    pub fn clear_history(&mut self) {
        self.history.clear();
    }

    /// Get version string
    pub fn version() -> &'static str {
        env!("CARGO_PKG_VERSION")
    }
}

impl Default for OxiLean {
    fn default() -> Self {
        Self::new()
    }
}

// ─── Helper functions ────────────────────────────────────────────────────────

/// Parse source with per-declaration error recovery.
/// Collects successfully parsed declarations; appends error messages for failures.
fn parse_source_recovering(source: &str, errors: &mut Vec<String>) -> Vec<Located<Decl>> {
    // From the source: a notation command applies to the rest of the file.
    let mut parser = Parser::from_source(source);
    let mut decls = Vec::new();

    while !parser.is_eof() {
        match parser.parse_decl() {
            Ok(located) => decls.push(located),
            Err(e) => {
                errors.push(e.to_string());
                // Advance past the problematic token to continue parsing
                parser.advance();
            }
        }
    }

    decls
}

/// A declaration's type as Lean prints it (the elaborator's port of Lean's printer: a labelled
/// `sorryAx` is `sorry`, `Bool.true` is `true`; GK-m09).
fn lean_text(env: &oxilean_kernel::Environment, ty: &oxilean_kernel::Expr) -> String {
    oxilean_elab::tactic::trace::render::print_expr(env, ty, &std::collections::HashMap::new())
}

/// Extract a `DeclInfo` from a parsed `Decl` using surface-level information.
fn decl_info_from_parse(decl: &Decl) -> Option<DeclInfo> {
    match decl {
        Decl::Theorem { name, .. } => Some(DeclInfo {
            name: name.clone(),
            kind: DeclKind::Theorem,
            ty: signature_type_hint(decl),
        }),
        Decl::Definition { name, .. } => Some(DeclInfo {
            name: name.clone(),
            kind: DeclKind::Definition,
            ty: signature_type_hint(decl),
        }),
        Decl::Axiom { name, .. } => Some(DeclInfo {
            name: name.clone(),
            kind: DeclKind::Axiom,
            ty: signature_type_hint(decl),
        }),
        Decl::Inductive { name, ty, .. } => Some(DeclInfo {
            name: name.clone(),
            kind: DeclKind::Inductive,
            ty: ty
                .as_ref()
                .map_or_else(|| "_".to_string(), |t| print_expr(&t.value)),
        }),
        Decl::Structure { name, .. } => Some(DeclInfo {
            name: name.clone(),
            kind: DeclKind::Structure,
            ty: "Type".to_string(),
        }),
        Decl::ClassDecl { name, .. } => Some(DeclInfo {
            name: name.clone(),
            kind: DeclKind::Class,
            ty: "Type".to_string(),
        }),
        Decl::InstanceDecl {
            name, class_name, ..
        } => {
            let inst_name = name
                .clone()
                .unwrap_or_else(|| format!("inst_{}", class_name));
            Some(DeclInfo {
                name: inst_name,
                kind: DeclKind::Instance,
                ty: signature_type_hint(decl),
            })
        }
        // Non-declaration commands don't produce DeclInfo
        _ => None,
    }
}

/// Extract the name from a parsed `Decl` (if it has one).
fn decl_name(decl: &Decl) -> Option<String> {
    match decl {
        Decl::Theorem { name, .. }
        | Decl::Definition { name, .. }
        | Decl::Axiom { name, .. }
        | Decl::Inductive { name, .. }
        | Decl::Structure { name, .. }
        | Decl::ClassDecl { name, .. }
        | Decl::ClassAbbrev { name, .. }
        | Decl::Namespace { name, .. }
        | Decl::SectionDecl { name, .. } => Some(name.clone()),
        Decl::Alias {
            names: AliasNames::Single(name),
            ..
        } => Some(name.clone()),
        Decl::InstanceDecl {
            name, class_name, ..
        } => Some(
            name.as_ref()
                .cloned()
                .unwrap_or_else(|| format!("inst_{}", class_name)),
        ),
        _ => None,
    }
}

/// The type hint of an axiom, definition, theorem or instance: its type
/// with the binders of the signature folded in (`∀ (n : Nat), P n` for
/// `theorem t (n : Nat) : P n`); for a definition written without a type,
/// its value with the binders folded in, as before.
fn signature_type_hint(decl: &Decl) -> String {
    match decl.full_type().or_else(|| decl.full_value()) {
        Some(e) => print_expr(&e.value),
        None => "_".to_string(),
    }
}

/// Get the CompletionKind for a declaration.
fn completion_kind_for_decl(decl: &Decl) -> CompletionKind {
    match decl {
        Decl::Theorem { .. } => CompletionKind::Theorem,
        Decl::Definition { .. } => CompletionKind::Definition,
        Decl::Axiom { .. } => CompletionKind::Definition,
        Decl::Inductive { .. } => CompletionKind::Definition,
        Decl::Structure { .. } | Decl::ClassDecl { .. } | Decl::ClassAbbrev { .. } => {
            CompletionKind::Definition
        }
        Decl::Alias { .. } => CompletionKind::Definition,
        Decl::InstanceDecl { .. } => CompletionKind::Definition,
        _ => CompletionKind::Keyword,
    }
}

/// Format a `DeclElabError` as a human-readable string.
fn format_elab_error(err: &DeclElabError) -> String {
    format!("elaboration warning: {}", err)
}

/// A warning at the start of a diagnostic's range (1-based line, 1-based UTF-16 column).
fn warning_at(message: String, diag: &FrontendDiagnostic) -> WarningInfo {
    WarningInfo {
        message,
        line: Some(diag.range.start.line + 1),
        column: Some(diag.range.start.character + 1),
    }
}

/// Base keyword and tactic completion items (always present).
fn base_keyword_completions() -> Vec<CompletionItem> {
    let keywords: Vec<(&str, &str, CompletionKind)> = vec![
        ("theorem", "theorem", CompletionKind::Keyword),
        ("def", "definition", CompletionKind::Keyword),
        ("lemma", "lemma", CompletionKind::Keyword),
        ("axiom", "axiom", CompletionKind::Keyword),
        ("inductive", "inductive type", CompletionKind::Keyword),
        ("structure", "structure", CompletionKind::Keyword),
        ("class", "type class", CompletionKind::Keyword),
        ("instance", "instance", CompletionKind::Keyword),
        ("abbrev", "reducible definition", CompletionKind::Keyword),
        ("example", "anonymous example", CompletionKind::Keyword),
        ("opaque", "opaque constant", CompletionKind::Keyword),
        ("forall", "universal quantifier", CompletionKind::Keyword),
        ("fun", "lambda", CompletionKind::Keyword),
        ("let", "let binding", CompletionKind::Keyword),
        ("match", "pattern match", CompletionKind::Keyword),
        ("by", "tactic block", CompletionKind::Keyword),
        ("intro", "intro tactic", CompletionKind::Tactic),
        ("apply", "apply tactic", CompletionKind::Tactic),
        ("exact", "exact tactic", CompletionKind::Tactic),
        ("simp", "simp tactic", CompletionKind::Tactic),
        ("rfl", "reflexivity", CompletionKind::Tactic),
        ("ring", "ring tactic", CompletionKind::Tactic),
        ("omega", "omega tactic", CompletionKind::Tactic),
        ("sorry", "sorry placeholder", CompletionKind::Tactic),
        ("cases", "cases tactic", CompletionKind::Tactic),
        ("induction", "induction tactic", CompletionKind::Tactic),
        ("constructor", "constructor tactic", CompletionKind::Tactic),
    ];

    keywords
        .into_iter()
        .map(|(label, detail, kind)| CompletionItem {
            label: label.to_string(),
            kind,
            detail: Some(detail.to_string()),
            documentation: None,
        })
        .collect()
}

fn generate_session_id() -> String {
    #[cfg(not(target_arch = "wasm32"))]
    {
        use std::time::{SystemTime, UNIX_EPOCH};
        let t = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        format!("session-{:x}", t)
    }
    #[cfg(target_arch = "wasm32")]
    {
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNTER: AtomicU64 = AtomicU64::new(1);
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        format!("session-wasm-{:x}", id)
    }
}

/// Convenience function: check source and return result
pub fn check_source(source: &str) -> CheckResult {
    let mut ox = OxiLean::new();
    ox.check(source)
}

/// Get OxiLean version
pub fn version() -> &'static str {
    OxiLean::version()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The WebAssembly `check` does not promise verification: admitted proofs are warnings, and
    /// `success` stays true.
    #[test]
    fn test_declaration_types_print_as_lean_prints_them() {
        // GK-m09: a definition whose type failed has the type `sorry` (Lean's `g : sorry`),
        // never the raw labelled `sorryAx … tag`; Bool's constructors print `true` / `false`.
        let mut ox = OxiLean::new();
        let result = ox.check(
            "def g : Foo.Typ := 1
def b : Bool := Bool.true
theorem c : Bool.true = true := rfl
",
        );
        let types: Vec<(&str, &str)> = result
            .declarations
            .iter()
            .map(|d| (d.name.as_str(), d.ty.as_str()))
            .collect();
        assert!(types.contains(&("g", "sorry")), "{types:?}");
        assert!(types.contains(&("b", "Bool")), "{types:?}");
        assert!(types.contains(&("c", "true = true")), "{types:?}");
    }

    #[test]
    fn test_check_reports_admitted_proofs_as_warnings() {
        let mut ox = OxiLean::new();
        let src = "theorem s (p : Prop) : p := sorry\ntheorem t (p : Prop) (hp : p) : p := by\n  exact hp\n";
        let result = ox.check(src);
        assert!(result.success);
        let messages: Vec<&str> = result.warnings.iter().map(|w| w.message.as_str()).collect();
        assert_eq!(messages.len(), 2, "{messages:?}");
        assert_eq!(messages[0], "declaration uses `sorry`");
        assert!(
            messages[1].starts_with("unverified proof: "),
            "{messages:?}"
        );
        assert_eq!(result.declarations.len(), 2);
        // A failed proof: the declaration is added (its proof admitted), its error a warning.
        let failed = ox.check("theorem f (p q : Prop) (hp : p) : q := by\n  exact hp\n");
        assert!(failed.success);
        assert_eq!(failed.declarations.len(), 1);
        assert_eq!(failed.warnings.len(), 1, "{:?}", failed.warnings);
        assert!(failed.warnings[0].message.starts_with("tactic warning: "));
    }

    #[test]
    fn test_check_empty() {
        let mut ox = OxiLean::new();
        let result = ox.check("");
        assert!(result.success);
        assert!(result.declarations.is_empty());
        assert!(result.errors.is_empty());
    }

    #[test]
    fn test_check_with_decls() {
        let mut ox = OxiLean::new();
        let src = "theorem foo : True := trivial\ndef bar := 42";
        let result = ox.check(src);
        assert!(result.success);
        assert_eq!(result.declarations.len(), 2);
    }

    #[test]
    fn test_check_real_names() {
        let mut ox = OxiLean::new();
        let src = "theorem foo : True := trivial";
        let result = ox.check(src);
        assert!(result.success);
        assert_eq!(result.declarations.len(), 1);
        assert_eq!(result.declarations[0].name, "foo");
        assert!(matches!(result.declarations[0].kind, DeclKind::Theorem));
    }

    #[test]
    fn test_check_definition_real_name() {
        let mut ox = OxiLean::new();
        let src = "def myDef := 42";
        let result = ox.check(src);
        // Should have a declaration with the real name
        assert_eq!(result.declarations.len(), 1);
        assert_eq!(result.declarations[0].name, "myDef");
        assert!(matches!(result.declarations[0].kind, DeclKind::Definition));
    }

    #[test]
    fn test_check_new_declaration_forms() {
        let mut ox = OxiLean::new();
        let src = "abbrev T : Type := Prop\nexample : Type := Prop\nexample := Prop\nopaque o : Type\ninstance instT : Type := Prop\ninstance (priority := low) : Inhabited Nat := sorry";
        let result = ox.check(src);
        assert!(result.errors.is_empty(), "{:?}", result.errors);
        let names: Vec<&str> = result
            .declarations
            .iter()
            .map(|d| d.name.as_str())
            .collect();
        // An `example` and an anonymous `instance` have no name (R3-m1).
        assert_eq!(names, vec!["T", "", "", "o", "instT", ""]);
        assert!(matches!(&result.declarations[1].kind, DeclKind::Other(k) if k == "example"));
        assert!(result
            .declarations
            .iter()
            .all(|d| !d.name.contains("_example")));
        assert!(matches!(result.declarations[4].kind, DeclKind::Instance));
        // The anonymous instance reports its full type, not only `Nat`.
        assert_eq!(result.declarations[5].ty, "Inhabited Nat");
    }

    /// R3-E6: a declaration behind an attribute, a modifier or a doc comment is listed with the
    /// kind and name of the declaration inside.
    #[test]
    fn test_check_wrapped_declarations_keep_kind_and_name() {
        let mut ox = OxiLean::new();
        let src = "@[simp] theorem w1 (p : Prop) (hp : p) : p := hp\n\n\
                   /-- doc -/\n@[inline] def w2 (n : Nat) : Nat := n\n\n\
                   private theorem w3 (p : Prop) (hp : p) : p := hp\n";
        let result = ox.check(src);
        assert!(result.errors.is_empty(), "{:?}", result.errors);
        let shown: Vec<(String, String)> = result
            .declarations
            .iter()
            .map(|d| (d.kind.to_string(), d.name.clone()))
            .collect();
        assert_eq!(
            shown,
            vec![
                ("theorem".to_string(), "w1".to_string()),
                ("definition".to_string(), "w2".to_string()),
                ("theorem".to_string(), "w3".to_string()),
            ]
        );
    }

    #[test]
    fn test_repl_help() {
        let mut ox = OxiLean::new();
        let result = ox.repl("#help");
        assert!(result.success);
        assert!(result.output.contains("#check"));
    }

    #[test]
    fn test_repl_check() {
        let mut ox = OxiLean::new();
        let result = ox.repl("#check Nat");
        assert!(result.success);
        assert!(result.output.contains("Nat"));
    }

    #[test]
    fn test_repl_goes_through_the_frontend() {
        let mut ox = OxiLean::new();
        // A declaration that parses but does not elaborate is not accepted.
        let bad = ox.repl("theorem bad (n : Nat) : n = no_such_thing := rfl");
        assert!(!bad.success, "{bad:?}");
        let why = bad.error.clone().unwrap_or_default();
        assert!(why.contains("theorem bad: not "), "{why}");
        assert!(!why.contains("NameNotFound"), "{why}");
        // An accepted one is in the environment from then on.
        let good = ox.repl("theorem good (p : Prop) (hp : p) : p := hp");
        assert!(good.success, "{good:?}");
        let check = ox.repl("#check good");
        assert!(check.success, "{check:?}");
        assert_eq!(check.output, "good : ∀ (p : Prop), p → p");
        // A term OxiLean cannot elaborate is not shown as its own type.
        let unknown = ox.repl("#check no_such_thing_xyz");
        assert!(!unknown.success, "{unknown:?}");
        assert!(unknown.output.is_empty(), "{unknown:?}");
        assert!(
            unknown
                .error
                .as_deref()
                .unwrap_or_default()
                .contains("no_such_thing_xyz"),
            "{unknown:?}"
        );
        // `#eval` evaluates; it never echoes its input.
        let eval = ox.repl("#eval Nat.succ Nat.zero");
        assert!(eval.success, "{eval:?}");
        assert_ne!(eval.output, "= Nat.succ Nat.zero");
    }

    #[test]
    fn test_hover_info_names_a_declaration_that_was_not_elaborated() {
        let ox = OxiLean::new();
        let src = "theorem ok (p : Prop) (hp : p) : p := hp\ntheorem bad (n : Nat) : n = no_such_thing := rfl\n";
        let ok = ox.hover_info(src, 0, 9).unwrap_or_default();
        assert_eq!(ok, "ok : ∀ (p : Prop), p → p");
        let bad = ox.hover_info(src, 1, 9).unwrap_or_default();
        assert!(bad.starts_with("bad : not "), "{bad}");
    }

    #[test]
    fn test_repl_history() {
        let mut ox = OxiLean::new();
        ox.repl("theorem foo : True := trivial");
        ox.repl("#check foo");
        assert_eq!(ox.history().len(), 2);
    }

    #[test]
    fn test_completions() {
        let ox = OxiLean::new();
        let completions = ox.completions("", 0, 0);
        assert!(!completions.is_empty());
        let labels: Vec<&str> = completions.iter().map(|c| c.label.as_str()).collect();
        assert!(labels.contains(&"theorem"));
        assert!(labels.contains(&"intro"));
    }

    #[test]
    fn test_completions_include_class_abbrev_and_alias_names() {
        let ox = OxiLean::new();
        let src = "class abbrev Both (α : Type) := Foo α, Bar α\nalias both_comm := Foo.comm";
        let completions = ox.completions(src, 0, 0);
        for name in ["Both", "both_comm"] {
            let item = completions
                .iter()
                .find(|c| c.label == name)
                .unwrap_or_else(|| panic!("`{name}` must be offered as a completion"));
            assert!(matches!(item.kind, CompletionKind::Definition));
        }
    }

    #[test]
    fn test_completions_from_source() {
        let ox = OxiLean::new();
        let src = "def myHelper := 1";
        let completions = ox.completions(src, 0, 0);
        let labels: Vec<&str> = completions.iter().map(|c| c.label.as_str()).collect();
        assert!(labels.contains(&"myHelper"));
    }

    #[test]
    fn test_format() {
        let ox = OxiLean::new();
        let src = "theorem foo : True := trivial";
        let result = ox
            .format(src)
            .expect("format should succeed for valid input");
        // Formatted output should contain the name and keyword
        assert!(result.contains("foo"));
        assert!(result.contains("theorem") || result.contains("lemma"));
    }

    #[test]
    fn test_format_empty() {
        let ox = OxiLean::new();
        let result = ox.format("").expect("format of empty should succeed");
        assert_eq!(result, "");
    }

    #[test]
    fn test_format_invalid() {
        let ox = OxiLean::new();
        // Completely invalid source should come back unchanged
        let src = "$$$ not valid oxilean $$$";
        let result = ox.format(src).expect("format should not error");
        assert_eq!(result, src);
    }

    #[test]
    fn test_version() {
        let v = OxiLean::version();
        assert!(!v.is_empty());
    }

    #[test]
    fn test_check_source_fn() {
        let result = check_source("theorem x : True := trivial");
        assert!(result.success);
    }

    #[test]
    fn test_session_id() {
        let ox1 = OxiLean::new();
        let ox2 = OxiLean::new();
        assert!(ox1.session_id().starts_with("session-"));
        assert!(ox2.session_id().starts_with("session-"));
    }

    #[test]
    fn test_clear_history() {
        let mut ox = OxiLean::new();
        ox.repl("foo");
        ox.repl("bar");
        assert_eq!(ox.history().len(), 2);
        ox.clear_history();
        assert_eq!(ox.history().len(), 0);
    }

    #[test]
    fn test_hover_info_with_source() {
        let ox = OxiLean::new();
        let src = "theorem foo : True := trivial";
        // Line 0 is the first line; hover over it
        let info = ox.hover_info(src, 0, 8);
        // Should return Some with the name and type
        assert!(info.is_some());
        let s = info.expect("expected hover info for theorem declaration");
        assert!(s.contains("foo"));
    }

    #[test]
    fn test_hover_info_empty() {
        let ox = OxiLean::new();
        assert!(ox.hover_info("", 0, 0).is_none());
    }
}
