//! **Gate G-N0 of mode N** (wave W11, step S2): whole files read from their text alone by
//! [`Frontend::parse_file`], compared with what real Lean made of them.
//!
//! The inputs are the 46 toolchain-only files of `tests/fixtures/w9c/study/` (written by the W9
//! verifier for the purpose, answered by real Lean with `goldparse` of `gold-tools-v2`:
//! `gold.jsonl` per file). Nothing of `gold.jsonl` is handed to the driver: the state before
//! every command is computed from the header and the commands before it. Every command record is
//! compared with the driver's command at the same index: the tree, the parse messages, the end
//! position (where the next command starts, unless Lean reported a parse error) and the range
//! (`stx.getPos?` .. `stx.getTailPos?`); the header tree likewise.
//!
//! Rows are split by the driver's own status ([`FrontendState::unknown`]): a command parsed in a
//! state known to be Lean's, and a command after the first command whose effect the driver does
//! not know (a **carried gap**, counted apart: such a row may parse differently).
//!
//! The expectations were written into the step's log before the first run (`w11-s2.PROGRESS.md`)
//! from the mode-G pins of the same files (`tests/engine_edge_study.rs`, 1,357 identical
//! commands, 46 identical headers) and the measured list of commands the command side does not
//! follow (`gate-data/w9c/mini/not-equal.tsv`): [`FIRST_GAPS`], [`CARRIED_ROWS`],
//! [`KNOWN_IDENTICAL`].
//!
//! With `--features instrument-faults`, [`planted_no_scoped_activation_is_caught`] runs the same
//! files with the planted fault `FrontendFault::NoScopedActivation`.
//!
//! Output (`OXILEAN_SYNTAX_OUT/w11-n0/rows-<run>.tsv`, else below `std::env::temp_dir()`): one
//! row per command and header.

#[path = "study/mod.rs"]
mod study;

use oxilean_syntax::canon::print;
use oxilean_syntax::frontend::{FileConfig, FileOutput, Frontend};
use oxilean_syntax::name::Name;
use oxilean_syntax::parser::{InputContext, ParserModuleContext};
use oxilean_syntax::syntax::BytePos;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::Arc;
use study::{Class, Fixture};

/// The first command of each file whose effect the driver cannot know (step S2b: the command
/// macros `mx4` (#7) and `mx9` (#18) of `w9c_c03_macro` are expanded, and the commands without
/// any macro or elaborator, `#pd8` (`w9c_c06_pdef` #19) and `y21` (`w9c_c07_syntax_more` #59),
/// are Lean's "elaboration function … has not been implemented" with a known state): the
/// `elab` command `el3` (#27, Lean code) and `def pd11` (#26, a handler's NotImplemented: `max`
/// is `Max.max`, as the design and `gate-data/w9c/mini/not-equal.tsv` name it). Since step S4f
/// a toolchain kind without a handler is not without effect by default (`frontend::decisions`):
/// `builtin_cbv_simproc` (`w9c_c05_scoped` #27, a toolchain macro not ported:
/// `MacroNotExpanded`), `deriving instance` (`w9c_e12_decls` #41), `aux_def` (`w9c_e13_quot` #10)
/// and `#eval` (`w9c_e20_attrs` #33) are named gaps (`ElabCommandEffectUnknown`).
///
/// Step S4i (rule E, user code in force, `frontend::usercode`) moves four of them: the `elab`
/// command `el3` itself is the registration (`w9c_c03_macro` #22, `UserCodeInForce` with the entry
/// `Rule` `elab`; its use was #27); `builtin_cbv_simproc` is a simproc declaration (#27, the entry
/// `Rule` `simproc`, the same command); `@[inherit_doc] def f2` (`w9c_e12_decls` #35) applies an
/// attribute whose row in the door table is `R` (`attr inherit_doc R`: the table's verdict,
/// applied as provisional data); and `w9c_e14_quotcat` #16 elaborates a `dynamicQuot` node (a
/// quotation of a category other than term, tactic and command), a `kind … C` row of the door
/// table (`UserCodeRunAt`). `#eval` (#33) is now `UserCodeRunAt` (`kind Lean.Parser.Command.eval
/// C`), at the same command.
///
/// Step S4k (door round six) moves two back: `inherit_doc` is an `attrnot` row, so
/// `w9c_e12_decls`' first gap is the `deriving instance` (#41) again; and `dynamicQuot` carries
/// the condition `quot-parser-decl`, under which no quotation of `w9c_e14_quotcat` is a door (its
/// categories, the toolchain parsers named in full and the `syntax` abbreviation `w9item`, a
/// description the port evaluates from the text): the file has no gap, as before step S4i.
///
/// Step S4s (entry 0) moves one: the `deriving instance Repr for Color` command (#41) is decided
/// by the rule of the text (`frontend::usercode`, module doc: the toolchain's handlers add
/// declarations only), so `w9c_e12_decls`' first gap is the `#eval` (#43, `UserCodeRunAt`);
/// #41 and #42 are known and identical to Lean.
const FIRST_GAPS: [(&str, usize); 6] = [
    ("w9c_c03_macro", 22),
    ("w9c_c05_scoped", 27),
    ("w9c_c06_pdef", 26),
    ("w9c_e12_decls", 43),
    ("w9c_e13_quot", 10),
    ("w9c_e20_attrs", 33),
];

/// The command records after those: 119 = 121 − 2 (`w9c_e12_decls` from #43, step S4s); 121 = 148 − 6 (`w9c_e12_decls` from #41 again) − 21
/// (`w9c_e14_quotcat` without gap again), step S4k; before S4k: 148 = 116 + 5 (`w9c_c03_macro` from #22 instead of #27) + 6
/// (`w9c_e12_decls` from #35 instead of #41) + 21 (`w9c_e14_quotcat` from #16, no gap before
/// step S4i); before S4i: 116; before S4f: 43 (55 − 28, 43 − 27); before
/// S2b: 82 (first gaps c03 #7, c06 #19, c07 #59).
const CARRIED_ROWS: usize = 119;

/// Known-state rows that differ from Lean, each with its established cause. None now: until
/// step S2b's entry 6, `w9c_c06_pdef` #25 (`def u10 := use10 pd10!`) differed, the `syntax`
/// command before it naming `def pd10 : ParserDescr := ParserDescr.node …` (#23), whose value
/// the handler of declarations did not evaluate; a `ParserDescr` definition written as
/// constructor applications with literal arguments is evaluated now
/// (`src/command/pdef/descr_val.rs`).
const KNOWN_DIFFERENT: [(&str, &str); 0] = [];

/// Command records parsed in a known state: every one identical.
/// The known rows of the S2b fixtures that differ, each with its cause. (Until the
/// module-system visibility was ported, `s2b_m01_module_private` #5 differed: `syntax "mq3"
/// Lean.Parser.Tactic.tacticSeq : term` in a `module` file whose import of `Lean` is not
/// `public` registers nothing in real Lean, `elabSyntax` running under `withExporting`,
/// `Lean/Elab/Syntax.lean`, line 432; the driver's public part of the
/// environment now hides those constants.)
///
/// (Until the `meta` check of the file's own parsers was ported, `s2b_m05_own_visibility` #12
/// (`def b4 := pq4 4`) differed: real Lean refuses `syntax "pq4" mypp : term` with "Declaration
/// `mypp` must be marked or imported as `meta` to be used as parser", `public def mypp :
/// Parser` not being `meta`; `Lean/Elab/Syntax.lean`, lines 100-101, `getIRPhases`.) None
/// differs now.
const S2B_KNOWN_DIFFERENT: [(&str, &str); 0] = [];

const KNOWN_IDENTICAL: usize = 1_357 - CARRIED_ROWS - KNOWN_DIFFERENT.len();

/// Files (and identical headers).
const FILES: usize = 46;

fn base() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/w9c/study")
}

fn out_dir() -> PathBuf {
    let dir = match std::env::var_os("OXILEAN_SYNTAX_OUT") {
        Some(v) if !v.is_empty() => PathBuf::from(v),
        _ => std::env::temp_dir().join("oxilean-syntax-w11"),
    };
    let dir = dir.join("w11-n0");
    std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
    dir
}

/// One compared item.
#[derive(Clone, Debug)]
struct Row {
    file: String,
    item: String,
    /// `known` or `carried`.
    state: &'static str,
    outcome: String,
    detail: String,
}

/// `whitespace` from `pos` (where the next command starts after a command that ends at `pos`).
fn after_ws(input: &InputContext, context: &ParserModuleContext, pos: usize) -> usize {
    use oxilean_syntax::parser::{run_parser_fn, ParserFn, ParserState};
    let p: ParserFn = Arc::new(oxilean_syntax::token::whitespace);
    let mut s = ParserState::new(input.input_string(), BytePos::new(pos));
    run_parser_fn(
        &p,
        input.clone(),
        context.clone(),
        context.env.token_table(),
        &mut s,
    );
    s.pos.byte_idx()
}

fn compare(f: &Fixture, out: &FileOutput, frontend: &Frontend, rows: &mut Vec<Row>) {
    let Some(header) = f.header.as_ref() else {
        return;
    };
    let id = f.row.id.clone();
    let push = |rows: &mut Vec<Row>, item: String, state, outcome: &str, detail: String| {
        rows.push(Row {
            file: id.clone(),
            item,
            state,
            outcome: outcome.to_owned(),
            detail,
        })
    };
    let ours = print(&out.header.output.syntax);
    let header_ok = ours == header.header_tree
        && out.header.output.gap.is_none()
        && out.header.header_messages.is_empty() != header.import_failed;
    push(
        rows,
        "h".into(),
        "known",
        if header_ok { "identical" } else { "different" },
        if header_ok {
            String::new()
        } else {
            format!(
                "ours {ours} (import messages {:?})\ngold {} (import failed {})",
                out.header.header_messages, header.header_tree, header.import_failed
            )
        },
    );
    if header.import_failed {
        return;
    }
    let input = InputContext::new(&f.input, &header.file);
    let commands: Vec<_> = out
        .commands
        .iter()
        .filter(|c| !c.output.syntax.is_of_kind(oxilean_syntax::api::eoi_kind()))
        .collect();
    if commands.len() != f.commands.len() {
        push(
            rows,
            "count".into(),
            "known",
            "different",
            format!(
                "ours {} commands, gold {}",
                commands.len(),
                f.commands.len()
            ),
        );
    }
    for (i, c) in f.commands.iter().enumerate() {
        let before = if i == 0 {
            &out.header.after
        } else {
            match out.commands.get(i - 1) {
                Some(step) => &step.after,
                None => break,
            }
        };
        let state = if before.unknown.is_some() {
            "carried"
        } else {
            "known"
        };
        let item = format!("c{i}");
        let Some(step) = out.commands.get(i) else {
            push(rows, item, state, "missing", String::new());
            continue;
        };
        if let Some(gap) = &step.output.gap {
            push(rows, item, state, "engine gap", gap.name());
            continue;
        }
        let tree = print(&step.output.syntax);
        let gold_msgs: Vec<String> = c
            .errors
            .iter()
            .filter(|e| e.phase == "parse")
            .map(|e| format!("{}:{}: {}", e.line, e.col, e.msg))
            .collect();
        let msgs: Vec<String> = step
            .output
            .messages
            .iter()
            .map(|m| format!("{}:{}: {}", m.position.line, m.position.column + 1, m.data))
            .collect();
        let context = frontend.context(before);
        let end = after_ws(&input, &context, c.range[1]);
        let range = step.range.map(|(a, b)| [a.byte_idx(), b.byte_idx()]);
        if tree != c.tree
            || step
                .output
                .syntax
                .is_of_kind(oxilean_syntax::api::eoi_kind())
        {
            push(
                rows,
                item,
                state,
                "different",
                format!("ours {tree}\ngold {}", c.tree),
            );
        } else if msgs != gold_msgs {
            push(
                rows,
                item,
                state,
                "message mismatch",
                format!("ours {msgs:?} gold {gold_msgs:?}"),
            );
        } else if !c.has_parse_error() && step.output.state.pos.byte_idx() != end {
            push(
                rows,
                item,
                state,
                "end different",
                format!("ours {} gold {end}", step.output.state.pos.byte_idx()),
            );
        } else if range != Some(c.range) {
            push(
                rows,
                item,
                state,
                "range different",
                format!("ours {range:?} gold {:?}", c.range),
            );
        } else {
            push(rows, item, state, "identical", String::new());
        }
    }
}

/// Every fixture through the driver; also the first gap of each file.
fn run(frontend: &Frontend, name: &str) -> (Vec<Row>, BTreeMap<String, (usize, String)>) {
    run_in(&base(), frontend, name)
}

/// The S2b fixtures (`tests/fixtures/frontend/files`, answered by real Lean: command macros,
/// local entries at `end`, a parse error inside a section, `with_weak_namespace` after `… in`,
/// local parser attributes of namespaced declarations).
fn base_s2b() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/frontend/files")
}

fn run_in(
    base: &std::path::Path,
    frontend: &Frontend,
    name: &str,
) -> (Vec<Row>, BTreeMap<String, (usize, String)>) {
    let mut rows = Vec::new();
    let mut gaps = BTreeMap::new();
    for row in study::manifest_in(base) {
        let f = Fixture::load_in(base, &row);
        if f.row.class == Class::D {
            continue;
        }
        let Some(header) = f.header.as_ref() else {
            continue;
        };
        let config = FileConfig {
            main_module: Name::from_display(&header.module).unwrap_or_else(|_| Name::anonymous()),
            ..FileConfig::plain(&header.file)
        };
        let out = frontend.parse_file(&f.input, &config);
        if let Some(last) = out.commands.last() {
            if let Some(gap) = &last.after.unknown {
                gaps.insert(
                    f.row.id.clone(),
                    (
                        gap.command_index.unwrap_or(usize::MAX),
                        format!("{:?}", gap.cause),
                    ),
                );
            }
        }
        compare(&f, &out, frontend, &mut rows);
    }
    let lines: Vec<String> = rows
        .iter()
        .map(|r| {
            format!(
                "{}\t{}\t{}\t{}\t{}",
                r.file,
                r.item,
                r.state,
                r.outcome,
                r.detail.replace('\n', " | ")
            )
        })
        .collect();
    let path = out_dir().join(format!("rows-{name}.tsv"));
    std::fs::write(&path, lines.join("\n") + "\n")
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    (rows, gaps)
}

fn count(rows: &[Row]) -> BTreeMap<(String, &'static str, String), usize> {
    let mut out = BTreeMap::new();
    for r in rows {
        let kind = if r.item == "h" { "header" } else { "command" };
        *out.entry((kind.to_owned(), r.state, r.outcome.clone()))
            .or_insert(0) += 1;
    }
    out
}

/// G-N0: the 46 files from their text alone.
#[test]
fn g_n0_toolchain_files_from_text_alone() {
    let frontend = Frontend::toolchain().expect("the shipped toolchain builds");
    let (rows, gaps) = run(&frontend, "default");
    for ((kind, state, outcome), n) in count(&rows) {
        eprintln!("G-N0: {kind}\t{state}\t{outcome}\t{n}");
    }
    for (file, (index, cause)) in &gaps {
        eprintln!("G-N0 first gap: {file} #{index}: {cause}");
    }
    let not_identical: Vec<&Row> = rows
        .iter()
        .filter(|r| r.state == "known" && r.outcome != "identical")
        .collect();
    for r in not_identical.iter().take(20) {
        eprintln!(
            "G-N0 known row not identical: {} {} {}: {}",
            r.file, r.item, r.outcome, r.detail
        );
    }
    let first: BTreeSet<(String, usize)> = gaps.iter().map(|(f, (i, _))| (f.clone(), *i)).collect();
    let expected: BTreeSet<(String, usize)> = FIRST_GAPS
        .iter()
        .map(|(f, i)| ((*f).to_owned(), *i))
        .collect();
    assert_eq!(first, expected, "the first state gap of each file");
    let headers = rows
        .iter()
        .filter(|r| r.item == "h" && r.outcome == "identical")
        .count();
    assert_eq!(headers, FILES, "identical headers");
    let carried = rows
        .iter()
        .filter(|r| r.item.starts_with('c') && r.state == "carried")
        .count();
    assert_eq!(carried, CARRIED_ROWS, "rows under a carried gap");
    let known_identical = rows
        .iter()
        .filter(|r| r.item.starts_with('c') && r.state == "known" && r.outcome == "identical")
        .count();
    let different: BTreeSet<(&str, &str)> = not_identical
        .iter()
        .map(|r| (r.file.as_str(), r.item.as_str()))
        .collect();
    assert_eq!(
        different,
        KNOWN_DIFFERENT.into_iter().collect::<BTreeSet<_>>(),
        "the known-state rows that are not identical"
    );
    assert_eq!(
        known_identical, KNOWN_IDENTICAL,
        "known-state rows identical"
    );
}

/// The S2b fixtures from their text alone (expectation written before the first run, from
/// the fixtures' sources and real Lean's answers): every command macro of
/// `s2b_c01_cmd_macro` is expanded (a definition, a `syntax` command, two commands, a
/// namespace with scoped syntax, a local notation in a section, a splice `$xs*`, a hygienic
/// namespace, a macro that uses a macro), `computed` (#27, 0-based as gold's `i`:
/// `$(Lean.mkIdent (x.getId ++ `z))`) included since step S4b's closed set of antiquotation
/// terms (its gap until then; the following record is equal to real Lean's in a known state);
/// `s2b_c02` and `s2b_c03` have no gap;
/// `s2b_c04_foreign_elab` and `s2b_c05_foreign_macro` (the file's elaborator attributes and
/// `macro_rules` for imported command kinds) get their first gap at the first command of such a
/// kind (`#check stillKnown`, #15, after `@[command_elab check]`; `#print Nat`, #5, after
/// `macro_rules | `(#print $x:ident) => …`), and every attribute that names an own kind
/// (`cmdA`, `cmdN` resolved at `NsA.Inner` as `NsA.cmdN`) leaves the toolchain commands known;
/// `s2b_c06_weak_in` (`with_weak_namespace` with `… in` on one line, before and inside it; a
/// weak namespace activates no scoped entry) has no gap; the `module` files `s2b_m01` (Lean
/// imported without `public`: a non-local `syntax` naming a parser of it registers nothing)
/// and `s2b_m02` (with `public`), `s2b_m03` (`Lean.Data.Json.Elab` imported without `public`:
/// "unknown category `json`, must be imported publicly" for a non-local `syntax`, a `json`
/// item, a `public` syntax abbreviation and a `macro`; the local ones register) and `s2b_m04`
/// (with `public`) have no gap; `s2b_m05_own_visibility` (the file's own declarations in a
/// `module` file: a syntax abbreviation or parser without `public` outside a `public section`
/// is private and a non-local `syntax` cannot name it; `public`, a `public section` and the
/// scopes inside it, `@[expose] public section`, `private` inside one, `(name := n)` local and
/// not) has no gap; `s2b_c07_namespaced_scoped` (`@[scoped term_parser] def Foo.p` scoped in
/// `Foo`, in `X.Foo` inside `namespace X`; a local parser of `A.B.lr` in a section; `_root_`)
/// has no gap; the `meta` check of imported toolchain parsers (`getIRPhases`: `isMarkedMeta`, else
/// the module's `irPhases`): `s2b_m06_imported_runtime` (`public import Lean.Parser.Term`: its
/// parsers and those below it refused, by full name, `local` or through `open … in`, in `syntax`
/// and `macro`; the marked `Lean.Parser.Attr.simp` of `Init.Tactics` accepted),
/// `s2b_m07_meta_import` (`public meta import`: accepted), `s2b_m08_mixed_phases` (a module reached
/// at run time and through a `meta import`: `.all`, accepted; `Lean.Parser.Term.Basic` only at run
/// time: refused) and `s2b_c08_nonmodule_phases` (not a `module`: `.all`) have no gap;
/// `s2b_c09_descr_term` (`ParserDescr` definitions written as constructor applications with
/// literal arguments, by position and by name, `.c`, `<|`, the default of `allowTrailingSep`,
/// each named by a `syntax` and used) has its first gap at #24, `ParserDescr.symbol (toString
/// "dq9!")` (not a literal: Lean's evaluator); and the known rows that differ are
/// [`S2B_KNOWN_DIFFERENT`].
#[test]
fn g_n0_s2b_fixtures_from_text_alone() {
    let frontend = Frontend::toolchain().expect("the shipped toolchain builds");
    let (rows, gaps) = run_in(&base_s2b(), &frontend, "s2b");
    for ((kind, state, outcome), n) in count(&rows) {
        eprintln!("G-N0 S2b: {kind}\t{state}\t{outcome}\t{n}");
    }
    for r in rows
        .iter()
        .filter(|r| r.state == "known" && r.outcome != "identical")
    {
        eprintln!(
            "G-N0 S2b known row not identical: {} {} {}: {}",
            r.file, r.item, r.outcome, r.detail
        );
    }
    let first: BTreeMap<String, usize> = gaps.iter().map(|(f, (i, _))| (f.clone(), *i)).collect();
    eprintln!("G-N0 S2b first gaps: {gaps:?}");
    assert_eq!(
        first,
        [
            // Step S4i: `@[command_elab cmdA] def elabA` (#2) applies `command_elab`, an `R` row
            // of the door table: the registration itself (until S4i: its first use, #15).
            ("s2b_c04_foreign_elab".to_owned(), 2),
            ("s2b_c05_foreign_macro".to_owned(), 5),
            ("s2b_c09_descr_term".to_owned(), 24),
            // `register_option` (a toolchain macro not ported, step S4f).
            ("s2b_m02_module_public".to_owned(), 4),
        ]
        .into_iter()
        .collect(),
        "the first state gap of each file"
    );
    let counts = count(&rows);
    let get = |kind: &str, state: &str, outcome: &str| {
        counts
            .get(&(kind.to_owned(), state_name(state), outcome.to_owned()))
            .copied()
            .unwrap_or(0)
    };
    assert_eq!(
        get("command", "carried", "identical") + get("command", "carried", "different"),
        // + 1: the command after `register_option` in `s2b_m02_module_public` (step S4f);
        // + 13: rule E (step S4i), `s2b_c04` from #2 instead of #15.
        2 + 1 + 5 + 1 + 13
    );
    assert_eq!(get("header", "known", "identical"), 17, "identical headers");
    assert_eq!(
        get("command", "known", "identical"),
        // − 1: `s2b_m02_module_public` from its `register_option` on (step S4f).
        // − 13: rule E (step S4i), the rows above.
        29 + 25 + 12 + 16 + 6 + 17 + 18 + 6 + 18 + 7 + 59 + 24 + 18 + 8 + 8 + 6 + 25 - 1 - 13,
        "known rows identical"
    );
    let different: BTreeSet<(&str, &str)> = rows
        .iter()
        .filter(|r| r.state == "known" && r.outcome != "identical")
        .map(|r| (r.file.as_str(), r.item.as_str()))
        .collect();
    assert_eq!(
        different,
        S2B_KNOWN_DIFFERENT.into_iter().collect::<BTreeSet<_>>(),
        "known rows not identical"
    );
}

/// The regeneration of the S2b fixtures: `goldparse` of `gold-tools-v2` (the binary named by
/// `OXILEAN_GOLDPARSE_BIN`, run with the toolchain's `LEAN_PATH` set by the caller, one process
/// per file, the command line of `gate-data/w9c/bin/gen.sh`) writes exactly the recorded
/// `gold.jsonl` (the header's `stats.seconds` aside).
#[test]
fn s2b_fixtures_regenerate() {
    let Some(bin) = std::env::var_os("OXILEAN_GOLDPARSE_BIN").filter(|b| !b.is_empty()) else {
        eprintln!("skipped: OXILEAN_GOLDPARSE_BIN is not set");
        return;
    };
    let out = out_dir().join("s2b-regen");
    std::fs::create_dir_all(&out).unwrap_or_else(|e| panic!("{}: {e}", out.display()));
    let strip = |line: &str| -> serde_json::Value {
        let mut v: serde_json::Value = serde_json::from_str(line).expect("a JSON record");
        if let Some(stats) = v.get_mut("stats").and_then(|s| s.as_object_mut()) {
            stats.remove("seconds");
        }
        v
    };
    for row in study::manifest_in(&base_s2b()) {
        let file = format!("{}.lean", row.id);
        let status = std::process::Command::new(&bin)
            .args(["--src", "."])
            .arg("--out")
            .arg(&out)
            .args([
                "--mode",
                "full",
                "--no-elide-body",
                "--no-elide-by",
                "--no-mathlib-options",
                "--force",
            ])
            .arg(&file)
            .current_dir(base_s2b().join(&row.id))
            .status()
            .expect("the goldparse binary can be started");
        assert!(status.success(), "{}: goldparse failed", row.id);
        let fresh = study::read(&out.join(format!("{}.jsonl", row.id)));
        let recorded = study::read(&base_s2b().join(&row.id).join("gold.jsonl"));
        let fresh: Vec<serde_json::Value> = fresh.lines().map(strip).collect();
        let recorded: Vec<serde_json::Value> = recorded.lines().map(strip).collect();
        assert!(fresh == recorded, "{}: real Lean's answer changed", row.id);
    }
}

fn state_name(state: &str) -> &'static str {
    if state == "known" {
        "known"
    } else {
        "carried"
    }
}

/// The planted fault `NoScopedActivation` (no scoped activation reaches the state stack): rows of
/// the files that use scoped syntax after `namespace` or `open` differ.
#[cfg(feature = "instrument-faults")]
#[test]
fn planted_no_scoped_activation_is_caught() {
    use oxilean_syntax::frontend::FrontendFault;
    let frontend = Frontend::toolchain()
        .expect("the shipped toolchain builds")
        .with_fault(FrontendFault::NoScopedActivation);
    let (rows, _) = run(&frontend, "fault-no-scoped-activation");
    let files: BTreeSet<&str> = rows
        .iter()
        .filter(|r| r.state == "known" && r.outcome != "identical")
        .filter(|r| !KNOWN_DIFFERENT.contains(&(r.file.as_str(), r.item.as_str())))
        .map(|r| r.file.as_str())
        .collect();
    eprintln!("NoScopedActivation: files with a known row not identical: {files:?}");
    // The design named c05, c08 and c09; c09 has no `namespace` and no `open` (its `scoped`
    // commands are at the top level), so no activation is involved there; e13 activates the
    // toolchain's scoped `aux_def` with `open Lean.Elab.Command` (its command #10).
    let expected: BTreeSet<&str> = ["w9c_c05_scoped", "w9c_c08_in_scoped", "w9c_e13_quot"]
        .into_iter()
        .collect();
    assert_eq!(files, expected, "the files the fault shows in");
    // The S2b fixture of weak namespaces: `open V in with_weak_namespace X …`, `open Z in …` and
    // `namespace W` activate scoped notations (rows 3, 5, 9, 12).
    let (rows, _) = run_in(&base_s2b(), &frontend, "fault-no-scoped-activation-s2b");
    let different: BTreeSet<&str> = rows
        .iter()
        .filter(|r| r.state == "known" && r.outcome != "identical")
        .map(|r| r.file.as_str())
        .collect();
    eprintln!("NoScopedActivation S2b: files with a known row not identical: {different:?}");
    assert!(
        different.contains("s2b_c06_weak_in"),
        "the weak-namespace fixture shows the fault"
    );
}

/// The planted fault `NoMacroExpansion` (step S2b: the file's command macros are not
/// expanded): `w9c_c03_macro` gets its first state gap at the first use of a command macro
/// (`mx4 genx := 5`, #7) again, and every other first gap stays.
#[cfg(feature = "instrument-faults")]
#[test]
fn planted_no_macro_expansion_is_caught() {
    use oxilean_syntax::frontend::FrontendFault;
    let frontend = Frontend::toolchain()
        .expect("the shipped toolchain builds")
        .with_fault(FrontendFault::NoMacroExpansion);
    let (_, gaps) = run(&frontend, "fault-no-macro-expansion");
    let first: BTreeSet<(String, usize)> = gaps.iter().map(|(f, (i, _))| (f.clone(), *i)).collect();
    eprintln!("NoMacroExpansion: first gaps {first:?}");
    let expected: BTreeSet<(String, usize)> = [
        ("w9c_c03_macro", 7),
        ("w9c_c05_scoped", 27),
        ("w9c_c06_pdef", 26),
        ("w9c_e12_decls", 43),
        ("w9c_e13_quot", 10),
        ("w9c_e20_attrs", 33),
    ]
    .into_iter()
    .map(|(f, i)| (f.to_owned(), i))
    .collect();
    assert_eq!(first, expected, "the first state gaps under the fault");
    // The S2b fixtures: the first use of a command macro (`mk_def a1 := 1`, #1).
    let (_, gaps) = run_in(&base_s2b(), &frontend, "fault-no-macro-expansion-s2b");
    eprintln!("NoMacroExpansion S2b: first gaps {gaps:?}");
    let first: BTreeSet<(String, usize)> = gaps.iter().map(|(f, (i, _))| (f.clone(), *i)).collect();
    assert_eq!(
        first,
        [
            ("s2b_c01_cmd_macro".to_owned(), 1),
            ("s2b_c04_foreign_elab".to_owned(), 2),
            ("s2b_c05_foreign_macro".to_owned(), 5),
            ("s2b_c09_descr_term".to_owned(), 24),
            // The partial `register_option` node of the misplaced `public meta import`
            // (a toolchain macro kind the port does not expand: its gap with or without the
            // fault, step S4f).
            ("s2b_m02_module_public".to_owned(), 4),
        ]
        .into_iter()
        .collect(),
        "the first state gaps of the S2b fixtures under the fault"
    );
}

/// The planted fault `NoForeignRules` (the file's rules for imported command kinds are
/// ignored): `s2b_c04` and `s2b_c05` lose their gaps, and `def z1 := zz1` of `s2b_c05` (#6,
/// where real Lean has the notation `zz1` the expanded `#print Nat` declared) is a known row
/// that differs.
#[cfg(feature = "instrument-faults")]
#[test]
fn planted_no_foreign_rules_is_caught() {
    use oxilean_syntax::frontend::FrontendFault;
    let frontend = Frontend::toolchain()
        .expect("the shipped toolchain builds")
        .with_fault(FrontendFault::NoForeignRules);
    let (rows, gaps) = run_in(&base_s2b(), &frontend, "fault-no-foreign-rules");
    let first: BTreeSet<(String, usize)> = gaps.iter().map(|(f, (i, _))| (f.clone(), *i)).collect();
    eprintln!("NoForeignRules: first gaps {first:?}");
    assert_eq!(
        first,
        [
            // Rule E (step S4i) does not depend on the fault: the registration of `s2b_c04`
            // (see `g_n0_s2b_fixtures_from_text_alone`).
            ("s2b_c04_foreign_elab".to_owned(), 2),
            ("s2b_c09_descr_term".to_owned(), 24),
            ("s2b_m02_module_public".to_owned(), 4)
        ]
        .into_iter()
        .collect(),
        "the first state gaps under the fault"
    );
    let different: BTreeSet<(&str, &str)> = rows
        .iter()
        .filter(|r| r.state == "known" && r.outcome != "identical")
        .map(|r| (r.file.as_str(), r.item.as_str()))
        .collect();
    eprintln!("NoForeignRules: known rows not identical {different:?}");
    assert!(
        different.iter().any(|(f, _)| *f == "s2b_c05_foreign_macro"),
        "the row after the expanded `#print` differs"
    );
}

/// The planted fault [`FrontendFault::NoExporting`](oxilean_syntax::frontend::FrontendFault)
/// (the public part of a `module` file's environment ignored) turns exactly the rows after the
/// hidden registrations different: `s2b_m01` #5 (`mq3` registered from a parser of a private
/// import), `s2b_m03` #1, #5, #13 (`jq1`, `jq3`, `jq6` registered in a category of a
/// private import) and `s2b_m05` #3, #18, #30, #44, #55, #58 (the file's own private
/// declarations named by a non-local `syntax`; #6, `myp`, is also refused by the `meta` check
/// since that was ported, so the fault does not change it); no gap appears.
#[test]
#[cfg(feature = "instrument-faults")]
fn planted_no_exporting_is_caught() {
    use oxilean_syntax::frontend::FrontendFault;
    let frontend = Frontend::toolchain()
        .expect("the shipped toolchain builds")
        .with_fault(FrontendFault::NoExporting);
    let (rows, gaps) = run_in(&base_s2b(), &frontend, "fault-no-exporting");
    let first: BTreeSet<(String, usize)> = gaps.iter().map(|(f, (i, _))| (f.clone(), *i)).collect();
    assert_eq!(
        first,
        [
            ("s2b_c04_foreign_elab".to_owned(), 2),
            ("s2b_c05_foreign_macro".to_owned(), 5),
            ("s2b_c09_descr_term".to_owned(), 24),
            ("s2b_m02_module_public".to_owned(), 4),
        ]
        .into_iter()
        .collect(),
        "the first state gaps are unchanged under the fault"
    );
    let different: BTreeSet<(&str, &str)> = rows
        .iter()
        .filter(|r| r.state == "known" && r.outcome != "identical")
        .map(|r| (r.file.as_str(), r.item.as_str()))
        .collect();
    eprintln!("NoExporting: known rows not identical {different:?}");
    assert_eq!(
        different,
        [
            ("s2b_m01_module_private", "c5"),
            ("s2b_m03_module_category", "c1"),
            ("s2b_m03_module_category", "c5"),
            ("s2b_m03_module_category", "c13"),
            ("s2b_m05_own_visibility", "c3"),
            ("s2b_m05_own_visibility", "c18"),
            ("s2b_m05_own_visibility", "c30"),
            ("s2b_m05_own_visibility", "c44"),
            ("s2b_m05_own_visibility", "c55"),
            ("s2b_m05_own_visibility", "c58"),
        ]
        .into_iter()
        .collect(),
        "the rows after the registrations Lean hides"
    );
}

/// The planted fault [`FrontendFault::NoOwnVisibility`](oxilean_syntax::frontend::FrontendFault)
/// (the file's own declarations without a visibility modifier public in a `module` file, the
/// port before W11 S2b instance 4; expectation written before the first run) turns exactly the
/// rows after the registrations Lean refuses for a private-by-default declaration different:
/// `s2b_m05_own_visibility` #3 (`jabo`), #44 (`jabv`, after the `end` of the `public section`)
/// and #58 (`meta def mypn`); #6 (`myp`, not `meta` either) is refused by the `meta` check as
/// well, so the fault does not change it; no gap appears.
#[test]
#[cfg(feature = "instrument-faults")]
fn planted_no_own_visibility_is_caught() {
    use oxilean_syntax::frontend::FrontendFault;
    let frontend = Frontend::toolchain()
        .expect("the shipped toolchain builds")
        .with_fault(FrontendFault::NoOwnVisibility);
    let (rows, gaps) = run_in(&base_s2b(), &frontend, "fault-no-own-visibility");
    let first: BTreeSet<(String, usize)> = gaps.iter().map(|(f, (i, _))| (f.clone(), *i)).collect();
    assert_eq!(
        first,
        [
            ("s2b_c04_foreign_elab".to_owned(), 2),
            ("s2b_c05_foreign_macro".to_owned(), 5),
            ("s2b_c09_descr_term".to_owned(), 24),
            ("s2b_m02_module_public".to_owned(), 4),
        ]
        .into_iter()
        .collect(),
        "the first state gaps are unchanged under the fault"
    );
    let different: BTreeSet<(&str, &str)> = rows
        .iter()
        .filter(|r| r.state == "known" && r.outcome != "identical")
        .map(|r| (r.file.as_str(), r.item.as_str()))
        .collect();
    eprintln!("NoOwnVisibility: known rows not identical {different:?}");
    let m05 = "s2b_m05_own_visibility";
    assert_eq!(
        different,
        [(m05, "c3"), (m05, "c44"), (m05, "c58")]
            .into_iter()
            .collect(),
        "the rows after the registrations Lean refuses"
    );
}

/// The planted fault
/// [`FrontendFault::NoNamespacedExpansion`](oxilean_syntax::frontend::FrontendFault) (a
/// namespaced declaration elaborated in the current scope; expectation written before the first
/// run) turns exactly these rows of `s2b_c07_namespaced_scoped` different: #3 and #5 (`spTok`
/// not registered: `scoped` outside a namespace), #9 (`sqTok` scoped in `X`, active there) and
/// #12 (`open X.Foo` does not activate it).
#[test]
#[cfg(feature = "instrument-faults")]
fn planted_no_namespaced_expansion_is_caught() {
    use oxilean_syntax::frontend::FrontendFault;
    let frontend = Frontend::toolchain()
        .expect("the shipped toolchain builds")
        .with_fault(FrontendFault::NoNamespacedExpansion);
    let (rows, _) = run_in(&base_s2b(), &frontend, "fault-no-namespaced-expansion");
    let different: BTreeSet<(&str, &str)> = rows
        .iter()
        .filter(|r| r.state == "known" && r.outcome != "identical")
        .map(|r| (r.file.as_str(), r.item.as_str()))
        .collect();
    eprintln!("NoNamespacedExpansion: known rows not identical {different:?}");
    let c07 = "s2b_c07_namespaced_scoped";
    assert_eq!(
        different,
        [(c07, "c3"), (c07, "c5"), (c07, "c9"), (c07, "c12"),]
            .into_iter()
            .collect(),
        "the rows after the namespaced registrations"
    );
}

/// The planted fault [`FrontendFault::SkipDelimitsLocal`](oxilean_syntax::frontend::FrontendFault)
/// (the observer is not told `end_local_scope`; the fault test of G-OBS on the fixtures, as the
/// design names it; expectation written before the first run): the local parser of the
/// namespaced declarations of `s2b_c03_namespaced_local` ends with their `end Foo` / `end Bar`,
/// so `lpTok` at #2, #4, #6 and `lqTok` at #9 are not parsed as Lean parses them, nor `lrTok`
/// of `s2b_c07_namespaced_scoped` at #15 (`@[local term_parser] def A.B.lr` in a section).
#[test]
#[cfg(feature = "instrument-faults")]
fn planted_skip_delimits_local_is_caught() {
    use oxilean_syntax::frontend::FrontendFault;
    let frontend = Frontend::toolchain()
        .expect("the shipped toolchain builds")
        .with_fault(FrontendFault::SkipDelimitsLocal);
    let (rows, _) = run_in(&base_s2b(), &frontend, "fault-skip-delimits-local");
    let different: BTreeSet<(&str, &str)> = rows
        .iter()
        .filter(|r| r.state == "known" && r.outcome != "identical")
        .map(|r| (r.file.as_str(), r.item.as_str()))
        .collect();
    eprintln!("SkipDelimitsLocal: known rows not identical {different:?}");
    let c03 = "s2b_c03_namespaced_local";
    assert_eq!(
        different,
        [
            (c03, "c2"),
            (c03, "c4"),
            (c03, "c6"),
            (c03, "c9"),
            ("s2b_c07_namespaced_scoped", "c15"),
        ]
        .into_iter()
        .collect(),
        "the rows after the local parsers of namespaced declarations"
    );
}

/// Resuming: every command parsed again from the kept snapshot before it gives the same tree,
/// messages and next snapshot position; the module loop of [`ModuleFrontend::parse_module`]
/// over the driver gives the same trees as [`Frontend::parse_file`].
#[test]
fn snapshots_resume_and_the_module_loop_agrees() {
    use oxilean_syntax::api::ModuleFrontend;
    let frontend = Frontend::toolchain().expect("the shipped toolchain builds");
    for id in ["w9c_c05_scoped", "w9c_c08_in_scoped", "w9c_e19_sections"] {
        let row = study::manifest_in(&base())
            .into_iter()
            .find(|r| r.id == id)
            .expect("the fixture is listed");
        let f = Fixture::load_in(&base(), &row);
        let file = f.header.as_ref().map_or("f.lean", |h| h.file.as_str());
        let config = FileConfig::plain(file);
        let out = frontend.parse_file(&f.input, &config);
        let input = InputContext::new(&f.input, file);
        for (k, step) in out.commands.iter().enumerate() {
            let before = if k == 0 {
                &out.header.after
            } else {
                &out.commands[k - 1].after
            };
            let again = frontend.command(&input, before, &config);
            assert_eq!(
                print(&again.output.syntax),
                print(&step.output.syntax),
                "{id} #{k}: resumed tree"
            );
            assert_eq!(again.output.messages, step.output.messages, "{id} #{k}");
            assert_eq!(
                again.after.parser_state, step.after.parser_state,
                "{id} #{k}"
            );
        }
        let module = frontend.parse_module(&input);
        let loop_trees: Vec<String> = module
            .commands
            .iter()
            .map(|c| print(&c.output.syntax))
            .collect();
        let file_trees: Vec<String> = out
            .commands
            .iter()
            .map(|c| print(&c.output.syntax))
            .collect();
        assert_eq!(loop_trees, file_trees, "{id}: the module loop");
    }
}

/// The planted fault [`FrontendFault::NoMetaCheck`](oxilean_syntax::frontend::FrontendFault)
/// (the `meta` check of `elabParserName?` skipped; expectation written before the first run):
/// `syntax "pq4" mypp : term` of `s2b_m05_own_visibility` registers `pq4`, so `def b4 := pq4 4`
/// at #12 is not parsed as Lean parses it.
#[test]
#[cfg(feature = "instrument-faults")]
fn planted_no_meta_check_is_caught() {
    use oxilean_syntax::frontend::FrontendFault;
    let frontend = Frontend::toolchain()
        .expect("the shipped toolchain builds")
        .with_fault(FrontendFault::NoMetaCheck);
    let (rows, _) = run_in(&base_s2b(), &frontend, "fault-no-meta-check");
    let different: BTreeSet<(&str, &str)> = rows
        .iter()
        .filter(|r| r.state == "known" && r.outcome != "identical")
        .map(|r| (r.file.as_str(), r.item.as_str()))
        .collect();
    eprintln!("NoMetaCheck: known rows not identical {different:?}");
    assert_eq!(
        different,
        [
            ("s2b_m05_own_visibility", "c12"),
            ("s2b_m06_imported_runtime", "c1"),
            ("s2b_m06_imported_runtime", "c3"),
            ("s2b_m06_imported_runtime", "c5"),
            ("s2b_m06_imported_runtime", "c9"),
            ("s2b_m06_imported_runtime", "c11"),
            ("s2b_m06_imported_runtime", "c13"),
            ("s2b_m06_imported_runtime", "c14"),
            ("s2b_m08_mixed_phases", "c1"),
            ("s2b_m08_mixed_phases", "c7"),
        ]
        .into_iter()
        .collect(),
        "the rows after the parsers Lean refuses"
    );
}

/// The planted fault [`FrontendFault::NoMetaMarks`](oxilean_syntax::frontend::FrontendFault)
/// (every imported toolchain parser taken as not `isMarkedMeta`; expectation written before the
/// first run, corrected twice: every `Init` module is `.all` or `.comptime`, `Init` being imported
/// plain and `meta`): `syntax "z10" Lean.termM!_ : term` of `s2b_m06_imported_runtime` (a `meta
/// def` of `Lean.Message`, a module imported for run time only) is refused, so `def c10 := z10
/// m! "a"` at #17 is not parsed as Lean parses it.
#[test]
#[cfg(feature = "instrument-faults")]
fn planted_no_meta_marks_is_caught() {
    use oxilean_syntax::frontend::FrontendFault;
    let frontend = Frontend::toolchain()
        .expect("the shipped toolchain builds")
        .with_fault(FrontendFault::NoMetaMarks);
    let (rows, _) = run_in(&base_s2b(), &frontend, "fault-no-meta-marks");
    let different: BTreeSet<(&str, &str)> = rows
        .iter()
        .filter(|r| r.state == "known" && r.outcome != "identical")
        .map(|r| (r.file.as_str(), r.item.as_str()))
        .collect();
    eprintln!("NoMetaMarks: known rows not identical {different:?}");
    assert_eq!(
        different,
        [("s2b_m06_imported_runtime", "c17")].into_iter().collect(),
        "the row after the marked parser"
    );
}

/// The planted fault `NoDescrEvaluation` (a `ParserDescr` definition written as constructor
/// applications is not evaluated): `w9c_c06_pdef`'s `syntax "use10 " pd10` is the gap of the
/// consumer rule (step S4n; until then #25 differed), and so is the first `syntax` of
/// `s2b_c09_descr_term` that names such a definition (until step S4n the command after each
/// such `syntax` differed, with no gap): Lean's "unknown parser" about a definition of the file
/// the constant table lacks is never taken as known.
#[test]
#[cfg(feature = "instrument-faults")]
fn planted_no_descr_evaluation_is_caught() {
    use oxilean_syntax::frontend::FrontendFault;
    let frontend = Frontend::toolchain()
        .expect("the shipped toolchain builds")
        .with_fault(FrontendFault::NoDescrEvaluation);
    let (rows, w9c_gaps) = run(&frontend, "fault-no-descr-evaluation");
    let different: BTreeSet<(&str, &str)> = rows
        .iter()
        .filter(|r| r.state == "known" && r.outcome != "identical")
        .map(|r| (r.file.as_str(), r.item.as_str()))
        .collect();
    eprintln!("NoDescrEvaluation (w9c): known rows not identical {different:?}");
    // Since step S4n the consumer rule (entry 1) defuses the fault in `w9c_c06_pdef`: Lean's
    // "unknown parser `pd10`" is about a definition of the file the constant table lacks, so
    // the `syntax` is the gap `UndecidedParserName` and no known row differs there.
    assert_eq!(different, BTreeSet::new(), "no known row differs (w9c)");
    let gap = w9c_gaps.get("w9c_c06_pdef");
    eprintln!("NoDescrEvaluation (w9c): the gap {gap:?}");
    assert!(
        gap.is_some_and(|(_, cause)| cause.contains("UndecidedParserName")),
        "the `syntax \"use10 \" pd10 : term` row is the consumer rule's gap"
    );
    let (rows, gaps) = run_in(&base_s2b(), &frontend, "fault-no-descr-evaluation-s2b");
    let different: BTreeSet<(&str, &str)> = rows
        .iter()
        .filter(|r| r.state == "known" && r.outcome != "identical")
        .map(|r| (r.file.as_str(), r.item.as_str()))
        .collect();
    eprintln!("NoDescrEvaluation (S2b): known rows not identical {different:?}");
    // Until step S4n the uses of the descriptions differed (#3, #6, #9, #12, …, #29) with no
    // gap; the consumer rule now makes the first use the gap `UndecidedParserName`: the fault
    // shows as a gap where the file has none.
    assert_eq!(different, BTreeSet::new(), "no known row differs (S2b)");
    let gap = gaps.get("s2b_c09_descr_term");
    eprintln!("NoDescrEvaluation (S2b): the gap {gap:?}");
    assert!(
        gap.is_some_and(|(_, cause)| cause.contains("UndecidedParserName")),
        "the first use of a description is the consumer rule's gap"
    );
}

/// The texts of the parser-name checks (`elabParserName?` and `elabSyntax`, `Lean/Elab/Syntax.lean`,
/// lines 90-101, 433-436): "unknown parser declaration/category/alias", "unknown category …, must
/// be imported publicly", "… must be marked or imported as `meta` to be used as parser",
/// "ambiguous parser".
fn is_check_message(text: &str) -> bool {
    [
        "unknown parser declaration/category/alias",
        "unknown category",
        "must be marked or imported as `meta`",
        "ambiguous parser",
    ]
    .iter()
    .any(|p| text.contains(p))
}

/// A check message: (file, command, text).
type CheckMessage = (String, usize, String);

/// The check messages of the S2b fixtures: (file, command, text), real Lean's (the `elab` errors
/// of `gold.jsonl`) and the port's (the effect messages), each before the file's first state gap.
fn check_messages(frontend: &Frontend) -> (BTreeSet<CheckMessage>, BTreeSet<CheckMessage>) {
    let base = base_s2b();
    let mut lean = BTreeSet::new();
    let mut port = BTreeSet::new();
    for row in study::manifest_in(&base) {
        if !row.id.starts_with("s2b_") {
            continue;
        }
        let f = Fixture::load_in(&base, &row);
        let Some(header) = f.header.as_ref() else {
            continue;
        };
        let config = FileConfig {
            main_module: Name::from_display(&header.module).unwrap_or_else(|_| Name::anonymous()),
            ..FileConfig::plain(&header.file)
        };
        let out = frontend.parse_file(&f.input, &config);
        let gap = out
            .commands
            .last()
            .and_then(|c| c.after.unknown.as_ref())
            .and_then(|g| g.command_index)
            .unwrap_or(usize::MAX);
        for (i, step) in out.commands.iter().enumerate().take(gap) {
            for m in &step.effect_messages {
                if is_check_message(&m.data) {
                    port.insert((row.id.clone(), i, m.data.clone()));
                }
            }
        }
        let gold = std::fs::read_to_string(base.join(&row.id).join("gold.jsonl"))
            .expect("the fixture's gold.jsonl");
        for line in gold.lines() {
            let r: serde_json::Value = serde_json::from_str(line).expect("a gold record");
            if r["type"] != "cmd" {
                continue;
            }
            let Some(i) = r["i"].as_u64().map(|i| i as usize) else {
                continue;
            };
            if i >= gap {
                continue;
            }
            for e in r["errors"].as_array().into_iter().flatten() {
                let text = e["msg"].as_str().unwrap_or_default();
                if e["phase"] == "elab" && is_check_message(text) {
                    lean.insert((row.id.clone(), i, text.to_owned()));
                }
            }
        }
    }
    (lean, port)
}

/// **G-MSG**: the messages of the parser-name checks the port gives (unknown parser, category
/// not imported publicly, parser not `meta`) are real Lean's, text for text and command for
/// command, on the S2b fixtures (22 messages, a constant named as `delabConst` shows it, `app`
/// under `open Lean.Parser.Term in`; expectation written before the first run).
#[test]
fn g_msg_s2b_check_messages_equal_lean() {
    let frontend = Frontend::toolchain().expect("the shipped toolchain builds");
    let (lean, port) = check_messages(&frontend);
    eprintln!("G-MSG: lean {} port {}", lean.len(), port.len());
    for d in lean.symmetric_difference(&port) {
        eprintln!("G-MSG differs: {d:?}");
    }
    assert_eq!(lean.len(), 13 + 7 + 2, "real Lean's check messages");
    assert_eq!(port, lean, "the port's check messages");
}

/// The planted fault [`FrontendFault::NoMetaCheck`](oxilean_syntax::frontend::FrontendFault) on
/// G-MSG: exactly the 9 `meta` messages are missing (`s2b_m05_own_visibility` #11, six of
/// `s2b_m06_imported_runtime`, two of `s2b_m08_mixed_phases`).
#[test]
#[cfg(feature = "instrument-faults")]
fn g_msg_fault_no_meta_check_is_caught() {
    use oxilean_syntax::frontend::FrontendFault;
    let frontend = Frontend::toolchain()
        .expect("the shipped toolchain builds")
        .with_fault(FrontendFault::NoMetaCheck);
    let (lean, port) = check_messages(&frontend);
    let missing: Vec<_> = lean.difference(&port).cloned().collect();
    assert!(port.is_subset(&lean), "no message the port invents");
    let meta = |file: &str, i: usize, p: &str| {
        (
            file.to_owned(),
            i,
            format!("Declaration `{p}` must be marked or imported as `meta` to be used as parser"),
        )
    };
    let m06 = "s2b_m06_imported_runtime";
    let m08 = "s2b_m08_mixed_phases";
    assert_eq!(
        missing.into_iter().collect::<BTreeSet<_>>(),
        [
            meta("s2b_m05_own_visibility", 11, "mypp"),
            meta(m06, 0, "Lean.Parser.Term.app"),
            meta(m06, 2, "Lean.Parser.Level.num"),
            meta(m06, 4, "Lean.Parser.Term.app"),
            meta(m06, 8, "Lean.Parser.Level.num"),
            meta(m06, 10, "app"),
            meta(m06, 12, "Lean.Parser.hexnum"),
            meta(m08, 0, "Lean.Parser.Term.app"),
            meta(m08, 6, "Lean.Parser.Tactic.tacticSeq"),
        ]
        .into_iter()
        .collect::<BTreeSet<_>>(),
        "the missing messages"
    );
}
