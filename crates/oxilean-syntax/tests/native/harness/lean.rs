//! **The Lean program of a native family** (W10 decision N5.2 point 2), generated from its case
//! files and written as `cases.lean` beside them (the ignored test `native_program_writes` of
//! `tests/native_harness.rs`, reading `OXILEAN_NATIVE_CASES`).
//!
//! The program depends only on the case files and the crate's embedded data (no path, no
//! environment variable), so that `program_is_current` can regenerate it anywhere:
//!
//! * the header imports `Lean` and, for the families whose natives live outside `import Lean`,
//!   their declaring modules ([`imports`]; a module that is deprecated at the pinned version
//!   with Lean's mark `-- deprecated_module: ignore`, [`DEPRECATED_IMPORTS`]);
//! * `open Lean Parser` (the case language's reading of identifiers, [`super::expr`]);
//! * the printing helpers of the engine oracles (`tests/engine/lean.rs`, from `def hexDigit` up
//!   to its `runCase`, and the context functions `ctxPrec`, `ctxForbid`, `ctxSaved`), reused as
//!   they are;
//! * `runNative`: `runCase` with the input context `mkInputContext input "<input>" (endPos :=
//!   ⟨end⟩)` (`end=`), the module context's options (`opt:`) and open declarations (`open=`);
//! * `printTokens`, run once before the cases: the `T` line, every token of `getTokenTable env`
//!   sorted (`String` order, which is the order of the UTF-8 bytes), each hexadecimal;
//! * one `#eval` per case; a case with private names runs in an `unsafe def` that takes each
//!   with `env.evalConst <type> {} <name>` (the name built with `Name.mkStr`/`Name.mkNum`, since
//!   a mangled name is no Lean identifier and `open private` does not exist in this Lean).

use super::cases::{NativeCase, NativeCtx, CASES_FILE, PORT_FILE, PROGRAM_FILE};
use super::expr::privates;
use oxilean_syntax::grammar::embedded::CORE_SIGNATURES;
use oxilean_syntax::name::{Name, NameComponent};
use oxilean_syntax::native::registry::FAMILIES;
use std::path::Path;

/// The modules a family's program imports (`Lean` first).
pub fn imports(family: &str) -> Result<&'static [&'static str], String> {
    Ok(match family {
        "comment" | "interp" | "html" | "verso" | "verso_quot" => &["Lean"],
        // Lake's TOML grammar is not part of `import Lean`.
        "toml" => &["Lean", "Lake.Toml"],
        // `jsxText` is a native of the crossref family.
        "crossref" => &[
            "Lean",
            "Mathlib.Tactic.CrossRefAttribute",
            "ProofWidgets.Data.Html.Jsx",
        ],
        "script" => &["Lean", "Mathlib.Util.Superscript"],
        other => return Err(format!("{other} is not a native family of the registry")),
    })
}

/// The modules of [`imports`] that are a `deprecated_module` at the pinned versions and are
/// imported all the same, because they are the ones that declare a native of the family
/// (`ProofWidgets.Jsx.jsxText` is declared by `ProofWidgets/Data/Html/Jsx.lean` and by no other
/// module). Lean warns about the import of such a module: a message about the program itself,
/// which would stand among the answers of the cases (it did, in the first answers of the crossref
/// family). The import line carries Lean's own mark `-- deprecated_module: ignore`
/// (`Lean/Elab/Import.lean:52-78`; ProofWidgets' `Data/Html.lean` imports the module that way),
/// which silences the warning and leaves the environment what the plain import makes it.
pub const DEPRECATED_IMPORTS: &[&str] = &["ProofWidgets.Data.Html.Jsx"];

/// The import line of one module of [`imports`].
pub fn import_line(module: &str) -> String {
    if DEPRECATED_IMPORTS.contains(&module) {
        format!("import {module} -- deprecated_module: ignore\n")
    } else {
        format!("import {module}\n")
    }
}

/// Whether a family's natives are Mathlib's (their answers live outside the repository).
pub fn is_mathlib_family(family: &str) -> bool {
    matches!(family, "crossref" | "script")
}

/// The family of a case directory: its last component when that is a family of the registry
/// (`tests/fixtures/native/<family>`), otherwise its parent's
/// (`handover/w10-oracles/<family>/<step>`).
pub fn family_of_dir(dir: &Path) -> Result<String, String> {
    let is_family = |p: Option<&Path>| -> Option<String> {
        let name = p?.file_name()?.to_str()?;
        FAMILIES
            .iter()
            .any(|f| f.name == name)
            .then(|| name.to_owned())
    };
    is_family(Some(dir))
        .or_else(|| is_family(dir.parent()))
        .ok_or_else(|| {
            format!(
                "{}: neither the directory nor its parent is named after a native family ({:?})",
                dir.display(),
                FAMILIES.iter().map(|f| f.name).collect::<Vec<_>>()
            )
        })
}

/// A Lean string literal of any text: `"`, `\`, newline, tab and carriage return escaped, other
/// control characters as `\uHHHH` (Lean reads a source file with its line ends normalized, so a
/// raw carriage return would not reach the program).
pub fn lean_string(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c if c.is_control() && (c as u32) < 0x1_0000 => {
                out.push_str(&format!("\\u{:04X}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A term of type `Name` for any name (`Name.mkStr`/`Name.mkNum` from the root).
pub fn name_term(name: &Name) -> String {
    name.components()
        .into_iter()
        .fold("Name.anonymous".to_owned(), |acc, c| match c {
            NameComponent::Str(s) => format!("(Name.mkStr {acc} {})", lean_string(s)),
            NameComponent::Num(n) => format!("(Name.mkNum {acc} {n})"),
        })
}

/// A name literal (`` `a.b ``, escaped as Lean prints names).
fn name_literal(text: &str) -> String {
    format!("`{}", Name::dotted(text))
}

/// The type of a constant from the toolchain's signature dump: its parameters (all explicit)
/// and its result, as `(T₁) → … → R` (each parameter type parenthesized).
pub fn signature_type(name: &str) -> Result<Option<String>, String> {
    for line in CORE_SIGNATURES.lines() {
        let record: serde_json::Value =
            serde_json::from_str(line).map_err(|e| format!("core.signatures.jsonl: {e}"))?;
        if record.get("type").and_then(|t| t.as_str()) != Some("signature")
            || record.get("name").and_then(|t| t.as_str()) != Some(name)
        {
            continue;
        }
        let result = record
            .get("result")
            .and_then(|r| r.as_str())
            .ok_or_else(|| format!("{name}: signature without result"))?;
        let mut parts = Vec::new();
        for param in record
            .get("params")
            .and_then(|p| p.as_array())
            .map_or(&[][..], |a| a.as_slice())
        {
            let binder = param.get("binder").and_then(|b| b.as_str());
            if binder != Some("default") {
                return Err(format!(
                    "{name}: a parameter with binder {binder:?}; write the type as an ascription"
                ));
            }
            let ty = param
                .get("type")
                .and_then(|t| t.as_str())
                .ok_or_else(|| format!("{name}: a parameter without type"))?;
            parts.push(format!("({ty})"));
        }
        parts.push(result.to_owned());
        return Ok(Some(parts.join(" → ")));
    }
    Ok(None)
}

/// The helpers of the engine oracles' program, reused: the printers and `ToFn` of phase 3a
/// (from `def hexDigit` up to `runCase`) and the context functions of phase 3d (`ctxPrec`,
/// `ctxForbid`, `ctxSaved`, which `adaptCacheableContext` takes in the case language; up to
/// `runCaseOpen`).
fn helpers() -> String {
    let slice = |text: &'static str, from: &str, to: &str| -> &'static str {
        let start = text.find(from).unwrap_or(0);
        let end = text.find(to).unwrap_or(text.len());
        text.get(start..end).unwrap_or_default()
    };
    format!(
        "{}{}",
        slice(crate::engine::lean::PRELUDE, "def hexDigit", "def runCase"),
        slice(
            crate::engine::lean::PRELUDE_3D,
            "def ctxPrec",
            "def runCaseOpen"
        )
    )
}

/// `runNative` and `printTokens`.
const RUN_NATIVE: &str = r#"def runNative (id : String) (p : ParserFn) (input : String) (start : Nat)
    (endPos : Option Nat) (pending : Bool) (opts : Options) (opens : List Name) :
    Elab.Command.CommandElabM Unit := do
  let env ← getEnv
  let ictx := match endPos with
    | some e =>
      if h : (⟨e⟩ : String.Pos.Raw) ≤ input.rawEndPos then
        mkInputContext input "<input>" (endPos := ⟨e⟩) (endPos_valid := h)
      else mkInputContext input "<input>"
    | none => mkInputContext input "<input>"
  let s0 := (mkParserState input).setPos ⟨start⟩
  let s0 := if pending then s0.mkUnexpectedError "pending error" else s0
  let pmctx : ParserModuleContext := { env, options := opts, openDecls := opens.map (OpenDecl.simple · []) }
  let s := p.run ictx pmctx (getTokenTable env) s0
  let status := if s.hasError then "error" else "ok"
  IO.println s!"R\t{id}\t{status}\t{s.pos.byteIdx}\t{s.lhsPrec}\t{hex (errText s)}\t{hex (stackText s.stxStack)}\t{hex (leafText s.stxStack)}\t{hex (recText s)}"

def printTokens : Elab.Command.CommandElabM Unit := do
  let env ← getEnv
  let toks := (Lean.Data.Trie.values (getTokenTable env)).qsort (fun a b => a < b)
  IO.println ("T" ++ String.join (toks.toList.map fun t => "\t" ++ hex t))

#eval printTokens

"#;

fn ctx_wrap(ctx: &NativeCtx, f: String) -> String {
    let mut changes = Vec::new();
    if let Some(n) = ctx.prec {
        changes.push(format!("prec := {n}"));
    }
    if let Some(n) = ctx.quot {
        changes.push(format!("quotDepth := {n}"));
    }
    if let Some(tk) = &ctx.forbid {
        changes.push(format!("forbiddenTks := #[{}]", lean_string(tk)));
    }
    if let Some(n) = ctx.saved {
        changes.push(format!("savedPos? := some ⟨{n}⟩"));
    }
    if changes.is_empty() {
        f
    } else {
        format!(
            "(adaptCacheableContextFn (fun c => {{ c with {} }}) {f})",
            changes.join(", ")
        )
    }
}

fn opts_term(ctx: &NativeCtx) -> String {
    ctx.opts
        .iter()
        .fold("({} : Options)".to_owned(), |acc, (name, value)| {
            format!("({acc}.setBool {} {value})", name_literal(name))
        })
}

fn opens_term(ctx: &NativeCtx) -> String {
    let names: Vec<String> = ctx.opens.iter().map(|ns| name_literal(ns)).collect();
    format!("([{}] : List Name)", names.join(", "))
}

/// The `runNative` call of a case, with the expression's Lean text.
fn run_call(case: &NativeCase, lean_expr: &str) -> String {
    let f = ctx_wrap(&case.ctx, format!("(ToFn.toFn ({lean_expr}))"));
    let end = case
        .ctx
        .end
        .map_or_else(|| "none".to_owned(), |e| format!("(some {e})"));
    format!(
        "runNative {} {f} {} {} {end} {} {} {}",
        lean_string(&case.id),
        lean_string(&case.input),
        case.start,
        case.pending,
        opts_term(&case.ctx),
        opens_term(&case.ctx)
    )
}

/// The Lean text of one case (`index` names its `unsafe def` when it has private names).
pub fn case_text(index: usize, case: &NativeCase) -> Result<String, String> {
    let privates = privates(&case.expr).map_err(|e| format!("{}: {e}", case.origin))?;
    if privates.names.is_empty() {
        return Ok(format!("#eval {}\n", run_call(case, &privates.lean_text)));
    }
    let mut out = format!(
        "unsafe def nativeCase{index} : Elab.Command.CommandElabM Unit := do\n  let env ← getEnv\n"
    );
    for (k, (name, ty)) in privates.names.iter().enumerate() {
        let ty = match ty {
            Some(ty) => ty.clone(),
            None => signature_type(name)?.ok_or_else(|| {
                format!(
                    "{}: {name} has no signature in data/core.signatures.jsonl; write its type \
                     as an ascription ({name} : T)",
                    case.origin
                )
            })?,
        };
        let parsed = Name::from_display(name).map_err(|e| format!("{name}: {e:?}"))?;
        out.push_str(&format!(
            "  let priv{k} ← match env.evalConst ({ty}) {{}} {} with\n    | .ok v => pure v\n    | .error e => throwError m!\"{{e}}\"\n",
            name_term(&parsed)
        ));
    }
    out.push_str(&format!("  {}\n", run_call(case, &privates.lean_text)));
    out.push_str(&format!("#eval nativeCase{index}\n"));
    Ok(out)
}

/// The whole program of a family.
pub fn program(family: &str, cases: &[NativeCase]) -> Result<String, String> {
    program_with(&format!("the family `{family}`"), imports(family)?, cases)
}

/// The program of a set of cases with the given header label and imports (the harness's own
/// self-check uses it with `["Lean"]`).
pub fn program_with(label: &str, imports: &[&str], cases: &[NativeCase]) -> Result<String, String> {
    let mut out = format!(
        "/-\nThe native oracles of {label} (generated by tests/native/harness/lean.rs \
         from {CASES_FILE} and {PORT_FILE}\nthrough the ignored test native_program_writes of \
         tests/native_harness.rs; do not edit). One Lean process,\nunder leanlock.sh; the output \
         (both streams) is cases.out.\n-/\n"
    );
    for module in imports {
        out.push_str(&import_line(module));
    }
    out.push_str("open Lean Parser\n\n");
    out.push_str(&helpers());
    out.push_str(RUN_NATIVE);
    for (i, case) in cases.iter().enumerate() {
        out.push_str(&case_text(i, case)?);
    }
    Ok(out)
}

/// The program of a case directory (its family from [`family_of_dir`]).
pub fn program_of_dir(dir: &Path) -> Result<String, String> {
    let family = family_of_dir(dir)?;
    let cases = super::cases::read_dir(dir)?;
    program(&family, &cases)
}

/// Writes `cases.lean` beside the case files; returns its path.
pub fn write_program(dir: &Path) -> Result<std::path::PathBuf, String> {
    let text = program_of_dir(dir)?;
    let path = dir.join(PROGRAM_FILE);
    std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(path)
}

/// `program_is_current` of a family: the stored `cases.lean` is the generator's output.
pub fn check_current(dir: &Path) -> Result<(), String> {
    let want = program_of_dir(dir)?;
    let path = dir.join(PROGRAM_FILE);
    let stored = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    if stored == want {
        Ok(())
    } else {
        let line = stored
            .lines()
            .zip(want.lines())
            .position(|(a, b)| a != b)
            .unwrap_or_else(|| stored.lines().count().min(want.lines().count()));
        Err(format!(
            "{} is not what the case files generate (first difference at line {}; run the \
             ignored test native_program_writes with OXILEAN_NATIVE_CASES={})",
            path.display(),
            line + 1,
            dir.display()
        ))
    }
}
