//! The class-C fixtures of task 1.5 (W9, D2): the 14 real-Lean tests of the engine study whose
//! answers need Mathlib or the Qq package. They live on the corpus side (nothing derived from
//! Mathlib is kept in the repository), in the layout of `tests/fixtures/study`
//! (`tests/study/mod.rs`), in the directory `OXILEAN_STUDY_MATHLIB_ROOT`; their states need the
//! Mathlib layer of the grammar dump `OXILEAN_GRAMMAR_ROOT`.
//!
//! * Not ignored (each prints `skipped: …` and passes when `OXILEAN_STUDY_MATHLIB_ROOT` is not
//!   set): the manifest's counts are the files' counts; every expected tree (header and command
//!   trees, trees of successful probes) reads through `canon` and prints back byte for byte.
//! * `gate_study_mathlib` (`#[ignore]`, fails without `OXILEAN_STUDY_MATHLIB_ROOT`, a complete
//!   Mathlib dump in `OXILEAN_GRAMMAR_ROOT`, `OXILEAN_MODORDER_ROOT` or `MATHLIB4_ROOT`, which
//!   the context tracker's data needs): every parser state resolves against the toolchain
//!   layer, Mathlib's layer and the file's own `grammar.jsonl`, and its token table is the union
//!   of the tokens the compiler computes for the resolved records; the leaves of every command
//!   tree and probe tree read back from the input with the token reader and the state's table
//!   (plus the scoped tokens of the toolchain's, Mathlib's and the file's records that the inner
//!   open declarations of the tree and, for a probe, of its command activate); every `#w7tok`
//!   probe agrees with that table, a probe under `open … in` with the scoped tokens of the
//!   namespaces the context tracker activates when the command is elaborated (`#w7tok` reads
//!   the table at elaboration: Lean's `resolveNamespace` in the command's context, and only
//!   the forms that activate when elaborated).
//! * `fault_study_mathlib` (`#[ignore]`): the same gate without Mathlib's layer must break
//!   exactly the resolution, token-table and leaf expectations ([`Gate::assert_caught`]).

#[path = "study/checks.rs"]
mod checks;
mod common;
mod gold;
#[path = "grammar/mod.rs"]
mod grammar;
#[path = "study/readback.rs"]
mod readback;
#[path = "study/script.rs"]
mod script;
#[path = "study/mod.rs"]
mod study;
use gold::table;

use checks::TokenCache;
use oxilean_syntax::canon::{print, read_tree, NameDoubt};
use oxilean_syntax::grammar::{embedded, Grammar, GrammarLayer, LayerKind};
use oxilean_syntax::name::Name;
use readback::{RawKinds, Report};
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use study::{Class, Fixture};
use table::Gate;

/// The directory of the class-C fixtures.
const ENV_STUDY_MATHLIB_ROOT: &str = "OXILEAN_STUDY_MATHLIB_ROOT";

/// The files of class C: the lines of `list.tsv` beside the study directory (the gate data's
/// `class-C/list.tsv`: id, source directory, file), the list the conversion of w9-data was made
/// from; the study directory's `MANIFEST.tsv` has one row per file of that list.
const FILES: usize = 14;

/// `list.tsv` beside the study directory (`OXILEAN_STUDY_MATHLIB_ROOT/../list.tsv`), when it is
/// there: the ids of class C in its order.
fn class_c_list(base: &Path) -> Option<Vec<String>> {
    let path = base.parent()?.join("list.tsv");
    let text = std::fs::read_to_string(&path).ok()?;
    Some(
        text.lines()
            .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
            .map(|l| l.split('\t').next().unwrap_or_default().to_owned())
            .collect(),
    )
}

/// The fixture directory, or `None` after printing `skipped: …`.
fn root() -> Option<PathBuf> {
    match std::env::var_os(ENV_STUDY_MATHLIB_ROOT) {
        Some(root) if !root.is_empty() => Some(PathBuf::from(root)),
        _ => {
            eprintln!("skipped: {ENV_STUDY_MATHLIB_ROOT} is not set");
            None
        }
    }
}

fn load(base: &Path) -> Vec<Fixture> {
    study::manifest_in(base)
        .iter()
        .map(|row| Fixture::load_in(base, row))
        .collect()
}

#[test]
fn class_c_manifest_counts_are_the_files() {
    let Some(base) = root() else { return };
    let fixtures = load(&base);
    assert_eq!(fixtures.len(), FILES);
    if let Some(list) = class_c_list(&base) {
        let mut listed = list.clone();
        listed.sort();
        let mut ids: Vec<String> = fixtures.iter().map(|f| f.row.id.clone()).collect();
        ids.sort();
        assert_eq!(listed, ids, "the manifest's files against list.tsv");
        assert_eq!(list.len(), FILES, "list.tsv");
    }
    for f in &fixtures {
        let r = &f.row;
        assert_eq!(r.class, Class::C, "{}", r.id);
        assert_eq!(r.bytes, f.input.len(), "{}: bytes", r.id);
        assert_eq!(r.commands, f.commands.len(), "{}: commands", r.id);
        let grammar_records = f.grammar.as_ref().map_or(0, |g| g.lines().count() - 1);
        assert_eq!(r.grammar_records, grammar_records, "{}: grammar", r.id);
        assert_eq!(r.messages, f.messages.len(), "{}: messages", r.id);
        let ok = f
            .probes
            .iter()
            .filter(|p| p.class == "parse" && p.ok.is_some());
        let fail = f
            .probes
            .iter()
            .filter(|p| p.class == "parse" && p.fail.is_some());
        assert_eq!(
            (r.parse_ok, r.parse_fail),
            (ok.count(), fail.count()),
            "{}: parse probes",
            r.id
        );
        let msgs: Vec<usize> = f.probes.iter().filter_map(|p| p.msg).collect();
        assert_eq!(
            msgs,
            (0..f.messages.len()).collect::<Vec<_>>(),
            "{}: one probe record per message",
            r.id
        );
    }
}

/// What `canon` makes of the trees: (trees, trees that do not read or print back, doubtful
/// names other than the identifiers of Mathlib's super- and subscript parsers, those
/// identifiers). The latter ([`NameDoubt::NotIdentifierText`], documented in `canon`: raw text
/// `ⁿ`, value `n`) occur in the probe trees of `t06_superscript`, `t17_superscript` and
/// `v02_mathlib_rules`.
fn canon_failures(fixtures: &[Fixture]) -> (usize, Vec<String>, Vec<String>, usize) {
    let mut trees = 0;
    let mut failures = Vec::new();
    let mut doubts = Vec::new();
    let mut script_idents = 0;
    let mut check = |text: &str, what: String| {
        trees += 1;
        match read_tree(text) {
            Ok(read) => {
                for d in &read.doubts {
                    if d.doubt == NameDoubt::NotIdentifierText {
                        script_idents += 1;
                    } else {
                        doubts.push(format!("{what}: {d:?}"));
                    }
                }
                if print(&read.syntax) != text {
                    failures.push(format!("{what}: does not print back"));
                }
            }
            Err(e) => failures.push(format!("{what}: {e}")),
        }
    };
    for f in fixtures {
        if let Some(h) = &f.header {
            check(&h.header_tree, format!("{} header", f.row.id));
        }
        for c in &f.commands {
            check(&c.tree, format!("{} command {}", f.row.id, c.i));
        }
        for p in &f.probes {
            if let Some(tree) = &p.ok {
                check(tree, format!("{} message {:?}", f.row.id, p.msg));
            }
        }
    }
    (trees, failures, doubts, script_idents)
}

#[test]
fn class_c_trees_read_and_print_back() {
    let Some(base) = root() else { return };
    let fixtures = load(&base);
    let (trees, failures, doubts, script_idents) = canon_failures(&fixtures);
    assert!(failures.is_empty(), "{failures:#?}");
    assert!(doubts.is_empty(), "{doubts:#?}");
    assert_eq!(script_idents as u64, SCRIPT_IDENTS);
    eprintln!("{trees} trees read and printed back");
}

/// The names of the gate's expectations (shared with the planted fault).
mod check {
    pub const FILES: &str = "class-C files";
    pub const COMMANDS: &str = "commands (states)";
    pub const TREES: &str = "trees read by canon";
    pub const CANON_FAILURES: &str = "trees that do not read or print back";
    pub const DOUBTS: &str = "doubtful names (other than super- and subscript identifiers)";
    pub const SCRIPT_IDENTS: &str = "super- and subscript identifiers (NotIdentifierText)";
    pub const UNRESOLVED: &str = "state entries or categories that do not resolve";
    pub const TOKEN_DIFFS: &str =
        "states whose token table is not the union of the records' tokens";
    pub const LEAF_FAILURES: &str = "leaves that do not read back";
    pub const PROBE_TREES: &str = "probe trees read back";
    pub const LISTED: &str = "trees listed before the read-back (script parsers)";
    pub const TOKEN_PROBES: &str = "token probes (not under `open … in`)";
    pub const TOKEN_PROBES_DISAGREE: &str = "token probes that disagree with the state's table";
    pub const TOKEN_PROBES_IN: &str = "token probes under `open … in`";
    pub const TOKEN_PROBES_IN_DISAGREE: &str = "token probes under `open … in` that disagree with the state's table plus the scoped tokens of the namespaces the tracker activates when the command is elaborated";
}

/// The pinned counts of the gate, measured on the conversion of w9-data (2026-12-01): 648 trees
/// (14 headers, 464 commands, 170 successful probes), 137 probe trees gated (33 trees listed),
/// 31 token probes outside `open … in` (9 more under it, gated apart since W9 instrument, I6:
/// [`TOKEN_PROBES_IN`]).
const COMMANDS: u64 = 464;
const TREES: u64 = 648;
const PROBE_TREES: u64 = 137;
const TOKEN_PROBES: u64 = 31;
const LISTED: u64 = 33;
/// Token probes under `open … in` (W9 instrument: gated; 9 in the conversion of w9-data).
const TOKEN_PROBES_IN: u64 = 9;
/// The identifiers of Mathlib's super- and subscript parsers in the probe trees (first run:
/// counted as doubts; they are the documented `NotIdentifierText` case of `canon`).
const SCRIPT_IDENTS: u64 = 17;

/// Whether a tree holds, below a node of a script parser's kind (outside an antiquotation), a
/// non-empty atom (the rule of gate 3's list, `tests/gold_leaves.rs`) or an identifier whose raw
/// text is not its value's text (amended after the first run, 4 leaves: `a ᵢⱼ` holds the
/// identifier `ij` of the mapped copy, raw text `ᵢⱼ`, which the token reader cuts at the token
/// `ᵢ`; like the atoms it comes from the mapped copy, not from the source).
fn script_listed(tree: &oxilean_syntax::syntax::Syntax, kinds: &BTreeSet<Name>) -> bool {
    let mut below = script::Below::default();
    script::below_script(tree, kinds, false, &mut below);
    below.atoms > 0 || below.idents > 0
}

/// The `(decl, kind)` of the `parser` records of a dump text (the kind is the declaration when
/// the record has none).
fn parser_kinds(text: &str) -> Vec<(Name, Name)> {
    let mut out = Vec::new();
    for line in text.lines().filter(|l| l.contains("\"type\":\"parser\"")) {
        let v: serde_json::Value = serde_json::from_str(line).expect("a dump record");
        let name = |key: &str| {
            v.get(key)
                .and_then(|x| x.as_str())
                .map(|t| Name::from_display(t).expect("a name"))
        };
        if let Some(decl) = name("decl") {
            let kind = name("kind").unwrap_or_else(|| decl.clone());
            out.push((decl, kind));
        }
    }
    out
}

/// R2d (`tests/study/readback.rs`), as gate 3 derives it (`tests/gold_leaves.rs`): the kinds of
/// the parser records that reach a parser with its own function taking no parser argument
/// (`opaque.tsv`: `type` without a `Lean.Parser.Parser` argument, `reached_from_parsers`), and
/// the kinds of every parser record plus the literal kinds; with the reaching declarations.
fn raw_kinds(dump: &Path, texts: &[&str]) -> (RawKinds, BTreeSet<Name>) {
    let table = grammar::read(&dump.join("opaque.tsv"));
    let mut reachers = BTreeSet::new();
    for line in table.lines().skip(1) {
        let cols: Vec<&str> = line.split('\t').collect();
        let (Some(ty), Some(reached)) = (cols.get(5), cols.get(8)) else {
            continue;
        };
        if ty.contains("Lean.Parser.Parser →") {
            continue;
        }
        for d in reached.split(',').filter(|d| !d.is_empty()) {
            reachers.insert(Name::from_display(d).expect("a declaration name"));
        }
    }
    let mut kinds = RawKinds::default();
    kinds
        .grammar
        .extend(readback::LITERAL_KINDS.iter().map(|k| Name::dotted(k)));
    for text in texts {
        for (decl, kind) in parser_kinds(text) {
            if reachers.contains(&decl) {
                kinds.raw.insert(kind.clone());
            }
            kinds.grammar.insert(kind);
        }
    }
    (kinds, reachers)
}

/// The kinds of R2d for one file: the environment's and those of the file's own records.
fn file_raw_kinds(env: &RawKinds, reachers: &BTreeSet<Name>, file: &str) -> RawKinds {
    let mut kinds = env.clone();
    for (decl, kind) in parser_kinds(file) {
        if reachers.contains(&decl) {
            kinds.raw.insert(kind.clone());
        }
        kinds.grammar.insert(kind);
    }
    kinds
}

/// Where the gate writes its summary: `OXILEAN_SYNTAX_OUT/w9-study-mathlib` (the system's
/// temporary directory when the variable is not set).
fn out_dir() -> PathBuf {
    let base = std::env::var_os(grammar::ENV_SYNTAX_OUT)
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let dir = base.join("w9-study-mathlib");
    std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
    dir
}

/// The token probes (`#w7tok`) whose answer differs from the token table of their state, with
/// the scoped tokens of the namespaces their command activates, for the probes with `under_in`
/// equal to `under_in`: (probes checked, disagreements).
///
/// `#w7tok` reads the token table **when it is elaborated**: under `open … in` the `open` was
/// elaborated first, so its namespaces are those the context tracker activates for the command
/// at elaboration time (`activated`: the tracker's transient activations, Lean's
/// `resolveNamespace` in the command's namespace and open declarations, and only the forms that
/// activate when elaborated: simple, `scoped`, `hiding`). Amended after the first run of W9
/// (w9-data: 9 probes under `open … in`, 3 disagreeing, read with the parse-time identifiers of
/// the tree taken as absolute namespace names; see the progress log of w9-instrument).
fn token_probe_disagreements(
    f: &Fixture,
    scoped: &HashMap<Name, BTreeSet<String>>,
    activated: &HashMap<usize, Vec<Name>>,
    under_in: bool,
) -> (usize, Vec<String>) {
    let states = f.states();
    let mut checked = 0;
    let mut out = Vec::new();
    for p in f
        .probes
        .iter()
        .filter(|p| p.class == "token" && p.under_in.unwrap_or(false) == under_in)
    {
        let (Some(i), Some(token), Some(present)) = (p.cmd, &p.token, p.present) else {
            out.push(format!(
                "{} message {:?}: incomplete token probe",
                f.row.id, p.msg
            ));
            continue;
        };
        let namespaces = activated.get(&i).map_or(&[][..], Vec::as_slice);
        let in_table = states[i].tokens.contains(token)
            || namespaces
                .iter()
                .any(|ns| scoped.get(ns).is_some_and(|t| t.contains(token)));
        checked += 1;
        if in_table != present {
            out.push(format!(
                "{} message {:?}: token {token:?}: Lean {present}, table {in_table} (activated {namespaces:?})",
                f.row.id, p.msg
            ));
        }
    }
    (checked, out)
}

/// The namespaces each command of a fixture activates when it is elaborated (the context
/// tracker's transient activations: what an `open … in` activates for its command), for the
/// commands that have a token probe under `open … in`. The tracker starts from the fixture's
/// header (its imports' namespaces and declarations, `gold::context::ContextData`) and
/// elaborates the trees of the commands before.
fn elaboration_activations(
    data: &gold::context::ContextData,
    f: &Fixture,
) -> HashMap<usize, Vec<Name>> {
    let wanted: BTreeSet<usize> = f
        .probes
        .iter()
        .filter(|p| p.class == "token" && p.under_in.unwrap_or(false))
        .filter_map(|p| p.cmd)
        .collect();
    let mut out = HashMap::new();
    if wanted.is_empty() {
        return out;
    }
    let path = f.dir.join("gold.jsonl");
    let text = grammar::read(&path);
    let first = text.lines().next().unwrap_or_default();
    let header: gold::reader::GoldHeader =
        serde_json::from_str(first).unwrap_or_else(|e| panic!("{}: header: {e}", path.display()));
    let order = data.order(&header);
    let mut tracker = data.tracker(&header.file, &header, &order);
    for c in &f.commands {
        let tree = readback::tree(&c.tree);
        if wanted.contains(&c.i) {
            let fx = tracker.clone().elaborate(&tree);
            out.insert(
                c.i,
                fx.transient_activations
                    .iter()
                    .chain(&fx.activations)
                    .map(|a| a.ns.clone())
                    .collect(),
            );
        }
        tracker.elaborate(&tree);
    }
    out
}

/// The gate; `with_mathlib` false is the planted fault (no Mathlib layer).
fn gate(name: &str, with_mathlib: bool) -> Gate {
    let base = PathBuf::from(common::required_var(ENV_STUDY_MATHLIB_ROOT));
    let dump = grammar::mathlib_root();
    let mut gate = Gate::start(&out_dir(), name);
    let mathlib: Arc<GrammarLayer> = grammar::env_layer(&dump, "mathlib", LayerKind::Mathlib);
    let fixtures = load(&base);
    gate.expect(check::FILES, FILES as u64, fixtures.len() as u64);
    let (trees, canon, doubts, script_idents) = canon_failures(&fixtures);
    gate.expect(check::SCRIPT_IDENTS, SCRIPT_IDENTS, script_idents as u64);
    gate.expect(check::TREES, TREES, trees as u64);
    gate.expect(check::CANON_FAILURES, 0, canon.len() as u64);
    gate.expect(check::DOUBTS, 0, doubts.len() as u64);
    let mut scoped_text = String::from(embedded::CORE_JSONL);
    if with_mathlib {
        scoped_text.push_str(&grammar::read(&dump.join("mathlib.jsonl")));
    }
    // The list written before the read-back (gate 3's rule, `tests/gold_leaves.rs`): the trees
    // holding a non-empty atom below a node of a script parser's kind, read from the dump.
    let kinds = script::script_kinds(&[
        embedded::CORE_JSONL,
        &grammar::read(&dump.join("mathlib.jsonl")),
    ]);
    let mut list = Vec::new();
    for f in &fixtures {
        for c in &f.commands {
            if script_listed(&readback::tree(&c.tree), &kinds) {
                list.push(format!("{}\tcommand\t{}", f.row.id, c.i));
            }
        }
        for p in f.probes.iter().filter(|p| p.ok.is_some()) {
            let tree = readback::tree(p.ok.as_deref().unwrap_or_default());
            if script_listed(&tree, &kinds) {
                list.push(format!("{}\tmessage\t{:?}", f.row.id, p.msg));
            }
        }
    }
    let list_path = table::write_list(&out_dir(), &format!("{name}-script-trees"), &list);
    gate.exceptions(
        &list_path,
        list.len(),
        "a tree holding a non-empty atom or an identifier whose raw text is not its value's below a node of a kind a mapping-applying def passes (gate 3's rule, identifiers added after the first run): read and reported, not gated",
    );
    gate.expect(check::LISTED, LISTED, list.len() as u64);
    let mathlib_text = grammar::read(&dump.join("mathlib.jsonl"));
    let (raw, reachers) = raw_kinds(&dump, &[embedded::CORE_JSONL, &mathlib_text]);
    gate.pin(
        "raw node kinds (R2d, from opaque.tsv)",
        9,
        raw.raw.len() as u64,
    );
    let mut listed = Report::default();
    let mut cache = TokenCache::default();
    let (mut token_probes, mut token_disagree) = (0, 0);
    let (mut in_probes, mut in_disagree) = (0, 0);
    let (mut states, mut unresolved, mut token_diffs) = (0, 0, 0);
    let mut commands = Report::default();
    let mut probes = Report::default();
    // The context tracker's data (the imports' namespaces and declarations, Lean's module
    // graph): what the token probes under `open … in` activate (amended after the first run).
    let context = gold::context::ContextData::load(&gold::dump::DumpRoot::load(&dump));
    for f in &fixtures {
        let activated = elaboration_activations(&context, f);
        let mut layers = vec![study::core_layer()];
        if with_mathlib {
            layers.push(mathlib.clone());
        }
        let grammar: Arc<Grammar> = f.grammar_over(&layers);
        let (n, u, d) = checks::resolve_in(f, grammar, true, &mut cache);
        states += n;
        unresolved += u.len();
        token_diffs += d.len();
        for x in u.iter().take(5) {
            gate.sample(format!("{}: unresolved {x}", f.row.id));
        }
        for x in d.iter().take(5) {
            gate.sample(x.clone());
        }
        let mut text = scoped_text.clone();
        text.push_str(f.grammar.as_deref().unwrap_or_default());
        let scoped = checks::scoped_tokens(Some(&text));
        let (checked, disagree) = token_probe_disagreements(f, &scoped, &activated, false);
        token_probes += checked;
        token_disagree += disagree.len();
        for x in disagree.iter().take(5) {
            gate.sample(x.clone());
        }
        let (checked, disagree) = token_probe_disagreements(f, &scoped, &activated, true);
        in_probes += checked;
        in_disagree += disagree.len();
        for x in &disagree {
            gate.sample(x.clone());
        }
        let file_raw = file_raw_kinds(&raw, &reachers, f.grammar.as_deref().unwrap_or_default());
        let r = checks::read_back_with(f, &scoped, &file_raw, &|tree| script_listed(tree, &kinds));
        commands.add(r.commands);
        probes.add(r.probes);
        listed.add(r.listed);
    }
    gate.expect(check::COMMANDS, COMMANDS, states as u64);
    gate.expect(check::UNRESOLVED, 0, unresolved as u64);
    gate.expect(check::TOKEN_DIFFS, 0, token_diffs as u64);
    let failures = commands.failures.len() + probes.failures.len();
    let list: Vec<String> = commands
        .failures
        .iter()
        .chain(&probes.failures)
        .cloned()
        .collect();
    let path = out_dir().join(format!("{name}-leaf-failures.txt"));
    std::fs::write(&path, list.join("\n")).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    for x in commands.failures.iter().chain(&probes.failures).take(20) {
        gate.sample(x.clone());
    }
    gate.expect(check::LEAF_FAILURES, 0, failures as u64);
    gate.expect(check::PROBE_TREES, PROBE_TREES, probes.trees as u64);
    gate.expect(check::TOKEN_PROBES, TOKEN_PROBES, token_probes as u64);
    gate.expect(check::TOKEN_PROBES_DISAGREE, 0, token_disagree as u64);
    // Under `open … in`: the namespaces the tracker activates when the command is elaborated
    // (gated since W9 instrument; reported apart before).
    gate.expect(check::TOKEN_PROBES_IN, TOKEN_PROBES_IN, in_probes as u64);
    gate.expect(check::TOKEN_PROBES_IN_DISAGREE, 0, in_disagree as u64);
    gate.pin("command leaves", 17_357, commands.leaves as u64);
    gate.pin("listed trees read (not gated)", 33, listed.trees as u64);
    gate.pin(
        "leaves of listed trees that do not read back (not gated)",
        54,
        listed.failures.len() as u64,
    );
    gate.pin("probe leaves", 977, probes.leaves as u64);
    // The rest of the commands' read-back, printed before and pinned now (W9 instrument 2, K1;
    // the note of the I7 run).
    for (what, pinned, measured) in [
        ("command trees read back", 464, commands.trees),
        ("command leaves by token", 16_199, commands.by_token),
        ("command leaves after a dot", 295, commands.after_dot),
        ("command Verso bodies", 0, commands.verso_bodies),
        ("command Verso leaves", 0, commands.verso_leaves),
        ("command leaves by text", 872, commands.by_text),
        ("command raw-text leaves", 0, commands.raw_text),
        ("command zero-width leaves", 286, commands.zero_width),
        ("command choice nodes", 9, commands.choices),
        (
            "command trees stopped at an error",
            0,
            commands.stopped_at_error,
        ),
        (
            "command leaves after a missing node",
            0,
            commands.after_missing,
        ),
    ] {
        gate.pin(what, pinned, measured as u64);
    }
    gate.note(format!("commands: {commands:?}"));
    gate
}

#[test]
#[ignore = "reads the class-C fixtures (OXILEAN_STUDY_MATHLIB_ROOT) and the Mathlib dump (OXILEAN_GRAMMAR_ROOT)"]
fn gate_study_mathlib() {
    gate("gate-study-mathlib", true).finish();
}

/// Planted fault: the gate without Mathlib's layer (its records and its scoped tokens). The
/// first run named the resolution and token-table expectations only; it also breaks the leaf
/// read-back (5 leaves of commands under `open … in` need the scoped tokens of Mathlib's
/// records), which was added after that run.
#[test]
#[ignore = "a planted fault of gate_study_mathlib"]
fn fault_study_mathlib() {
    gate("fault-study-mathlib-without-mathlib-layer", false).assert_caught(&[
        check::UNRESOLVED,
        check::TOKEN_DIFFS,
        check::LEAF_FAILURES,
    ]);
}
