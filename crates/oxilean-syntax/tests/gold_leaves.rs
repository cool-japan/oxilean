//! **Gate 3 of task 2.1, leaf alignment**: the leaves of every gold command tree read back from
//! the source (`MATHLIB4_ROOT`, after Lean's `crlfToLf`) with the token table of gold's state
//! for that command, by the rules R1–R6 of `tests/study/readback.rs`.
//!
//! # The list written before the pass (by a rule on the gold tree)
//!
//! Mathlib's script parsers parse a *mapped* copy of the source (super- and subscript
//! characters replaced by their normal forms) and align the result with the source: their atoms
//! hold mapped text that is not in the source (`(num "2")` for `₂`). Which node kinds come from
//! such a parser is read from the grammar dump, not named here: a `def` record whose body
//! applies a constant to a `mapping` argument passes the kind of its nodes as a `name`
//! argument ([`script_kinds`]). A command whose gold tree holds a non-empty atom below a node of
//! such a kind, not inside an antiquotation below it (`<kind>.antiquot` nodes are read from the
//! source by `mkAntiquot`'s parser), is listed (`gate3-synthetic-atoms.list`) before the alignment pass reads any
//! source; the listed commands are read and reported, not gated.
//!
//! The identifiers below such nodes keep the source text as raw text and the mapped name as
//! value (`w8b-canon`): commands holding one whose raw text is not the text of its value are
//! counted, with their overlap with the listed commands.
//!
//! # Readings added after the first pass (data-driven rules, not lists of failures)
//!
//! The first pass with the study's rules R1–R6 gave 442,254 aligned commands, 633 with a
//! failure, 197 with an R6 mismatch, and 154 listed (the antiquotation exclusion below came
//! after it). The rules added since, each a reading of Lean's source:
//!
//! * R3a (`tests/study/readback.rs`): the atom of a `fieldIdx` node is read by `fieldIdxFn`.
//! * R2d (`tests/study/readback.rs`): below the nodes of parsers that reach a parser with its
//!   own function taking no parser argument (`opaque.tsv`), the leaves the opaque function built
//!   itself (whose nearest node has a kind of no parser record and no literal kind: JSX text,
//!   raw symbols, tag ids) are matched by text, byte for byte (a leaf ending in whitespace is
//!   not followed by more); every other leaf there is read by the normal rules (tightened by
//!   W8's gatekeeper, R13: 2,308 leaves, pinned; before: every leaf below such a node, 4,188).
//! * An `open` inside a command (`open … in` prefix, term or tactic `open … in`) activates
//!   scoped tokens that gold's state does not hold (`_FORMAT.txt`): they are added for that
//!   command ([`gold::scoped`]; parse time, `withOpenDeclFnCore`, `Lean/Parser/Extension.lean`:
//!   `openSimple` and `openScoped` only).
//! * The list's antiquotation exclusion (above).
//!
//! * `gate_leaves` (`#[ignore]`): every command not listed aligns (an `open … in` command
//!   too: no leniency since W8's gatekeeper, R13); the files with carriage returns are counted.

#[path = "study/readback.rs"]
mod readback;

mod gold;

use gold::dump::DumpRoot;
use gold::reader::{corpus_files, GoldFile, GoldState, SetCache};
use gold::scoped::{gold_open_decls, parse_time_opened_namespaces, ScopedTokens};
use gold::sources::read_source;
use gold::table::{write_list, Gate, Table};
use oxilean_syntax::env::resolve_namespace;
use oxilean_syntax::module::{header_imports, import_modules, Import, ImportLine, OLeanLevel};
use oxilean_syntax::name::Name;
use oxilean_syntax::syntax::Syntax;
use readback::{token_table, RawKinds, Source};
use std::collections::{BTreeSet, HashMap};
use std::time::Instant;

/// The node kinds produced by parsers that parse a mapped copy of the source: the `name`
/// arguments of the `def` records whose body applies something to a `mapping` argument.
fn script_kinds(dump_texts: &[&str]) -> BTreeSet<Name> {
    fn walk(v: &serde_json::Value, out: &mut BTreeSet<Name>) {
        match v {
            serde_json::Value::Object(map) => {
                if let Some(serde_json::Value::Array(args)) = map.get("args") {
                    let mapped = args
                        .iter()
                        .any(|a| a.get("t").and_then(|t| t.as_str()) == Some("mapping"));
                    if mapped {
                        for a in args {
                            if a.get("t").and_then(|t| t.as_str()) == Some("name") {
                                if let Some(kind) = a.get("v").and_then(|k| k.as_str()) {
                                    out.insert(Name::from_display(kind).expect("a kind name"));
                                }
                            }
                        }
                    }
                }
                map.values().for_each(|x| walk(x, out));
            }
            serde_json::Value::Array(l) => l.iter().for_each(|x| walk(x, out)),
            _ => {}
        }
    }
    let mut out = BTreeSet::new();
    for text in dump_texts {
        for line in text.lines().filter(|l| l.contains("\"mapping\"")) {
            let v: serde_json::Value = serde_json::from_str(line).expect("a dump record");
            if v.get("type").and_then(|t| t.as_str()) == Some("def") {
                if let Some(body) = v.get("body") {
                    walk(body, &mut out);
                }
            }
        }
    }
    out
}

/// What lies below the script nodes of a tree: non-empty atoms, identifiers whose raw text is
/// not their value's text.
#[derive(Default)]
struct Below {
    atoms: usize,
    idents: usize,
}

fn below_script(stx: &Syntax, kinds: &BTreeSet<Name>, inside: bool, out: &mut Below) {
    match stx {
        Syntax::Node(n) => {
            // An antiquotation (`mkAntiquot`: kind `<k>.antiquot`, …) is read from the source by
            // the antiquotation parser, not from the mapped copy.
            let antiquot = n.kind.last_str() == Some("antiquot");
            let inside = !antiquot && (inside || kinds.contains(&n.kind));
            n.args
                .iter()
                .for_each(|a| below_script(a, kinds, inside, out));
        }
        Syntax::Atom(a) if inside && !a.val.is_empty() => out.atoms += 1,
        Syntax::Ident(i) if inside && *i.raw_val != *i.val.to_string() => out.idents += 1,
        _ => {}
    }
}

/// The imports of a gold header (`HeaderSyntax.imports`).
fn file_imports(header: &gold::reader::GoldHeader) -> Vec<Import> {
    let lines: Vec<ImportLine> = header
        .imports
        .iter()
        .map(|i| ImportLine {
            module: Name::from_display(&i.module).expect("a module name"),
            public: i.public,
            meta: i.meta,
            all: i.all,
        })
        .collect();
    header_imports(header.is_module, header.is_prelude(), &lines)
}

fn is_open_in(kind: &str, tree: &str) -> bool {
    kind == "Lean.Parser.Command.in"
        && tree.starts_with("(Lean.Parser.Command.in (Lean.Parser.Command.open ")
}

/// R2d: the kinds of the parser records that reach a parser with its own function taking no
/// parser argument (`opaque.tsv` of the grammar dump: `type` without a `Lean.Parser.Parser`
/// argument; `reached_from_parsers`: the parser declarations that reach it).
fn raw_kinds(dump: &DumpRoot) -> (RawKinds, BTreeSet<Name>) {
    let text = std::fs::read_to_string(dump.root.join("opaque.tsv")).unwrap_or_default();
    let mut decls: BTreeSet<Name> = BTreeSet::new();
    for line in text.lines().skip(1) {
        let cols: Vec<&str> = line.split('\t').collect();
        let (Some(ty), Some(reached)) = (cols.get(5), cols.get(8)) else {
            continue;
        };
        if ty.contains("Lean.Parser.Parser →") {
            continue;
        }
        for d in reached.split(',').filter(|d| !d.is_empty()) {
            decls.insert(Name::from_display(d).expect("a declaration name"));
        }
    }
    let kind_of = |p: &gold::dump::RawParser| p.kind.clone().unwrap_or_else(|| p.decl.clone());
    let all = || dump.core.parsers.iter().chain(dump.mathlib.parsers.iter());
    let kinds = RawKinds {
        raw: all()
            .filter(|p| decls.contains(&p.decl))
            .map(kind_of)
            .collect(),
        grammar: all()
            .map(kind_of)
            .chain(readback::LITERAL_KINDS.iter().map(|k| Name::dotted(k)))
            .collect(),
    };
    (kinds, decls)
}

/// The kinds of R2d for one file: those of the environment and those of the file's own parser
/// records.
fn file_raw_kinds(
    env: &RawKinds,
    reachers: &BTreeSet<Name>,
    local: Option<&gold::dump::RawLayer>,
) -> RawKinds {
    let mut kinds = env.clone();
    for p in local.map(|l| l.parsers.as_slice()).unwrap_or_default() {
        let kind = p.kind.clone().unwrap_or_else(|| p.decl.clone());
        if reachers.contains(&p.decl) {
            kinds.raw.insert(kind.clone());
        }
        kinds.grammar.insert(kind);
    }
    kinds
}

#[test]
#[ignore = "reads the gold dump, the grammar dump and the Mathlib sources"]
fn gate_leaves() {
    let gold_root = gold::gold_root();
    let mathlib = gold::dir_var(gold::ENV_MATHLIB4_ROOT);
    let dump = DumpRoot::from_env();
    let out = gold::out_dir("w8d-state");
    let mut gate = Gate::start(&out, "gate3-leaves");

    // 1. The list, before the pass.
    let read = |name: &str| std::fs::read_to_string(dump.root.join(name)).unwrap_or_default();
    let (core_text, mathlib_text) = (read("core.jsonl"), read("mathlib.jsonl"));
    let kinds = script_kinds(&[&core_text, &mathlib_text]);
    gate.report("script node kinds (from the dump)", kinds.len() as u64);
    for k in &kinds {
        gate.note(format!("script node kind: {k}"));
    }
    let kind_texts: Vec<String> = kinds.iter().map(|k| k.to_string()).collect();
    let started = Instant::now();
    let mut listed: BTreeSet<(String, usize)> = BTreeSet::new();
    let mut script_idents: BTreeSet<(String, usize)> = BTreeSet::new();
    let mut ident_occurrences = 0u64;
    let mut graph: HashMap<Name, Vec<Import>> = HashMap::new();
    for path in corpus_files(&gold_root) {
        let mut file = GoldFile::open(&gold_root, &path);
        graph.insert(
            Name::from_display(&file.header.module).expect("a module name"),
            file_imports(&file.header),
        );
        while let Some(c) = file.next_command() {
            if !kind_texts.iter().any(|k| c.tree.contains(k.as_str())) {
                continue;
            }
            let mut below = Below::default();
            below_script(&c.tree().syntax, &kinds, false, &mut below);
            if below.atoms > 0 {
                listed.insert((file.key.clone(), c.i));
            }
            if below.idents > 0 {
                script_idents.insert((file.key.clone(), c.i));
                ident_occurrences += below.idents as u64;
            }
        }
    }
    let lines: Vec<String> = listed.iter().map(|(k, i)| format!("{k}\t{i}")).collect();
    let list = write_list(&out, "gate3-synthetic-atoms", &lines);
    gate.exceptions(
        &list,
        lines.len(),
        "a non-empty atom below a node whose kind a mapping-applying def passes (read, not gated)",
    );
    let ident_lines: Vec<String> = script_idents
        .iter()
        .map(|(k, i)| format!("{k}\t{i}"))
        .collect();
    write_list(&out, "gate3-script-identifiers", &ident_lines);
    gate.expect(
        "commands with synthetic atoms (listed before the pass)",
        148,
        listed.len() as u64,
    );
    gate.expect(
        "commands with script identifiers",
        75,
        script_idents.len() as u64,
    );
    gate.expect("script identifiers", 149, ident_occurrences);
    gate.report(
        "overlap of the two sets of commands",
        listed.intersection(&script_idents).count() as u64,
    );
    gate.note(format!(
        "list pass: {:.1} s",
        started.elapsed().as_secs_f64()
    ));

    let (raw, reachers) = raw_kinds(&dump);
    gate.report(
        "raw node kinds (R2d, from opaque.tsv)",
        raw.raw.len() as u64,
    );
    for k in &raw.raw {
        gate.note(format!("raw node kind (R2d): {k}"));
    }
    let env_scoped = ScopedTokens::of_environment(&dump);
    gate.report(
        "namespaces with scoped tokens",
        env_scoped.by_ns.len() as u64,
    );

    // 2. The pass.
    let mut sets = SetCache::new(&gold_root, 16);
    let mut rows = Table::create(
        &out,
        "gate3-leaves-files",
        &[
            "file",
            "commands",
            "aligned",
            "listed",
            "failed",
            "open_in_mismatch",
            "carriage_returns",
        ],
    );
    let mut failures = Table::create(
        &out,
        "gate3-leaves-failures",
        &["file", "i", "kind", "failure"],
    );
    let (mut commands, mut aligned, mut failed, mut open_in_cmds) = (0u64, 0u64, 0u64, 0u64);
    let (mut listed_aligned, mut listed_failed) = (0u64, 0u64);
    let (mut cr_files, mut cr_count, mut beyond_end, mut files) = (0u64, 0u64, 0u64, 0u64);
    let mut total = readback::Report::default();
    let (mut open_cmds, mut open_extended) = (0u64, 0u64);
    let mut open_checked = 0u64;
    let mut open_missing: std::collections::BTreeMap<String, u64> = Default::default();
    let mut open_missing_rows: Vec<String> = Vec::new();
    let mut listed_ok: Vec<String> = Vec::new();
    for path in corpus_files(&gold_root) {
        let mut file = GoldFile::open(&gold_root, &path);
        if file.header.import_failed {
            continue;
        }
        files += 1;
        let source = read_source(&mathlib, &file.key);
        if source.carriage_returns > 0 {
            cr_files += 1;
            cr_count += source.carriage_returns as u64;
        }
        let mut state = GoldState::after_header(&file.header, &mut sets);
        let mut reader = Source::new(&source.text, &file.key, token_table(&state.tokens));
        let fd = dump.file(&file.key);
        reader.set_raw_kinds(file_raw_kinds(&raw, &reachers, fd.local.as_ref()));
        let local_text = std::fs::read_to_string(dump.local_path(&file.key)).ok();
        let mut scoped = env_scoped.with_file(fd.local.as_ref(), local_text.as_deref());
        let order = import_modules(
            &graph,
            &file_imports(&file.header),
            OLeanLevel::of_header(file.header.is_module),
        );
        let main_module =
            Name::from_display(&file.header.module).unwrap_or_else(|_| Name::anonymous());
        let mut last_extended = false;
        let mut decl_prefixes: HashMap<Name, String> = HashMap::new();
        let mut decl_names: HashMap<Name, String> = HashMap::new();
        let mut open_seen: BTreeSet<String> = BTreeSet::new();
        let (mut f_cmds, mut f_aligned, mut f_listed, mut f_failed, mut f_open) = (0, 0, 0, 0, 0);
        while let Some(c) = file.next_command() {
            state.apply(&c);
            let ns = Name::from_display(&c.ns).unwrap_or_else(|_| Name::anonymous());
            scoped.register(ns.clone());
            // Gold's `open` against the file's namespace set: every simple open declaration
            // names a namespace (`open` fails otherwise). A miss is classified: a declaration
            // or a prefix of a declaration of this file (registered by its elaboration), a
            // namespace the environment dump records for the file's own module (which the
            // file's imports do not load), or a namespace of no dump.
            for entry in c.open.iter().filter(|e| !e.contains(' ')) {
                if !open_seen.insert(entry.clone()) {
                    continue;
                }
                open_checked += 1;
                let Ok(n) = Name::from_display(entry) else {
                    continue;
                };
                if !scoped.is_namespace(&n, &order) {
                    let class = if let Some(k) = decl_names.get(&n) {
                        format!("file-declaration:{k}")
                    } else if let Some(k) = decl_prefixes.get(&n) {
                        format!("file-declaration-prefix:{k}")
                    } else if scoped.registered_by(&n, &main_module) {
                        // The environment dump's entry of the file's own module (W8E-6).
                        "own-module-entry".to_owned()
                    } else {
                        "outside-the-dump".to_owned()
                    };
                    *open_missing
                        .entry(format!("{}/{class}", file.header.mode))
                        .or_insert(0) += 1;
                    open_missing_rows.push(format!(
                        "{}\t{}\t{}\t{entry}\t{class}",
                        file.key, file.header.mode, c.i
                    ));
                }
            }
            for d in &c.decls {
                if let Ok(name) = Name::from_display(&d.name) {
                    let full = ns.append(&name);
                    decl_names.entry(full.clone()).or_insert(d.keyword.clone());
                    let mut p = full.get_prefix();
                    while !p.is_anonymous() && !decl_prefixes.contains_key(&p) {
                        decl_prefixes.insert(p.clone(), d.keyword.clone());
                        p = p.get_prefix();
                    }
                }
            }
            let tree = c.tree().syntax;
            // An `open` inside the command (an `… in` prefix, a term or tactic `open … in`):
            // the tokens of the scoped entries it activates (not in gold's state).
            let mut opened = Vec::new();
            parse_time_opened_namespaces(&tree, &mut opened);
            let mut activated = BTreeSet::new();
            if !opened.is_empty() {
                open_cmds += 1;
                let open_decls = gold_open_decls(&c.open);
                let resolved: Vec<Name> = opened
                    .iter()
                    .flat_map(|id| {
                        resolve_namespace(&|n| scoped.is_namespace(n, &order), &ns, &open_decls, id)
                    })
                    .collect();
                activated = scoped.tokens_of(&resolved);
                activated.retain(|t| !state.tokens.contains(t));
            }
            if !activated.is_empty() {
                open_extended += 1;
                let mut tokens = state.tokens.clone();
                tokens.extend(activated.iter().cloned());
                reader.set_tokens(token_table(&tokens));
            } else if !c.tok_add.is_empty() || !c.tok_del.is_empty() || last_extended {
                reader.set_tokens(token_table(&state.tokens));
            }
            last_extended = !activated.is_empty();
            commands += 1;
            f_cmds += 1;
            if c.range[1] > source.text.len() {
                beyond_end += 1;
            }
            let ctx = format!("{} command {}", file.key, c.i);
            let rep = reader.read_command(&tree, c.range, c.parse_error(), &ctx);
            let ok = rep.failures.is_empty();
            let is_listed = listed.contains(&(file.key.clone(), c.i));
            if is_listed {
                f_listed += 1;
                if ok {
                    listed_aligned += 1;
                    listed_ok.push(format!("{}\t{}", file.key, c.i));
                } else {
                    listed_failed += 1;
                }
            } else if ok {
                aligned += 1;
                f_aligned += 1;
            } else {
                if is_open_in(&c.kind, &c.tree) {
                    open_in_cmds += 1;
                    f_open += 1;
                }
                failed += 1;
                f_failed += 1;
                for msg in rep.failures.iter().take(3) {
                    failures.row(&[
                        file.key.clone(),
                        c.i.to_string(),
                        c.kind.clone(),
                        msg.clone(),
                    ]);
                    gate.sample(msg.clone());
                }
            }
            let mut rep = rep;
            rep.failures.clear();
            total.add(rep);
        }
        rows.row(&[
            file.key.clone(),
            f_cmds.to_string(),
            f_aligned.to_string(),
            f_listed.to_string(),
            f_failed.to_string(),
            f_open.to_string(),
            source.carriage_returns.to_string(),
        ]);
    }
    gate.report("files", files);
    write_list(&out, "gate3-open-not-namespace", &open_missing_rows);
    gate.report(
        "distinct (file, simple open declaration) checked",
        open_checked,
    );
    for (k, v) in &open_missing {
        gate.report(
            &format!("open declarations not a namespace of the file's set: {k}"),
            *v,
        );
    }
    gate.report("commands", commands);
    gate.expect("commands not listed that align", 443_090, aligned);
    gate.expect("commands not listed with a failure", 0, failed);
    gate.report(
        "of the failures, commands with an `open … in` (no leniency since R13)",
        open_in_cmds,
    );
    gate.report("listed commands that align anyway", listed_aligned);
    write_list(&out, "gate3-listed-but-aligned", &listed_ok);
    gate.report("commands with an open declaration inside", open_cmds);
    gate.report(
        "commands read with tokens an inner open activates",
        open_extended,
    );
    gate.expect(
        "leaves read by text below raw kinds (R2d)",
        2_308,
        total.raw_text as u64,
    );
    gate.report("listed commands that do not align", listed_failed);
    gate.report("leaves", total.leaves as u64);
    gate.report("leaves read by the token reader", total.by_token as u64);
    gate.report("leaves read after a dot (R3)", total.after_dot as u64);
    gate.report(
        "leaves matched by text (R2, R2b, R2c)",
        total.by_text as u64,
    );
    gate.report("verso regions (R2a)", total.verso_bodies as u64);
    gate.report("zero-width leaves (R1)", total.zero_width as u64);
    gate.report("choice nodes (R4)", total.choices as u64);
    gate.report(
        "commands stopped at the parse error (R5a)",
        total.stopped_at_error as u64,
    );
    gate.report("leaves after a missing (R5)", total.after_missing as u64);
    gate.report("files whose source has a carriage return", cr_files);
    gate.report("carriage returns in those files", cr_count);
    gate.expect("commands ending beyond the source text", 0, beyond_end);
    gate.finish();
}

/// Hermetic: the rule finds the script kinds of a def record applying a `mapping` argument, and
/// nothing in a record without one.
#[test]
fn script_kinds_come_from_mapping_defs() {
    let with = r#"{"type":"def","name":"A.p","body":{"t":"opaque","name":"A.scriptParser","args":[{"t":"mapping","name":"A.M"},{"t":"str","v":"x"},{"t":"name","v":"A.kind"}]}}"#;
    let without = r#"{"type":"def","name":"A.q","body":{"t":"opaque","name":"A.other","args":[{"t":"str","v":"mapping"},{"t":"name","v":"A.notKind"}]}}"#;
    let kinds = script_kinds(&[&format!("{with}\n{without}\n")]);
    assert_eq!(
        kinds.into_iter().collect::<Vec<_>>(),
        vec![Name::dotted("A.kind")]
    );
}
