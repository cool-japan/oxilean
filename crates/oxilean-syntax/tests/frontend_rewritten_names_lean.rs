//! **Step S4v, eighth run: declarations whose text is not what Lean elaborates** (findings A-M1,
//! A-M2, R1b-F1, R1b-F2 and R1b-F4 of its check), against real Lean.
//!
//! A macro rule in force rewrites a parent of a structure or the body of a definition, and a
//! macro makes a `let rec`; a `mutual` block registers fewer namespaces than its elements would
//! outside, and runs nothing when Lean refuses it. The fixtures are those of
//! `tests/frontend_generated_names_lean.rs` (same directory, same generator); each file with a
//! gap holds a free control before it (but `pl_gen_declnamepriv`, where every name is in doubt).

#[path = "common/mod.rs"]
mod common;
#[path = "plain_support/mod.rs"]
mod plain_support;

use oxilean_syntax::env::generated::StoredTactic;
use oxilean_syntax::frontend::summary::{ModuleSummary, SummaryStatus};
use oxilean_syntax::frontend::{FileConfig, Frontend};
use oxilean_syntax::name::Name;
use plain_support::{
    compare_trees, dir, layered, module_summaries, read, regenerate, row_differences, Expected,
    NOT_PLAIN,
};

/// The modules of the inputs, in import order (path below `src/`, module name).
const MODULES: &[(&str, &str)] = &[
    ("PlGenH", "PlGenH"),
    ("PlGenI", "PlGenI"),
    ("PlGenR", "PlGenR"),
    ("PlGenS", "PlGenS"),
    ("PlGenJ", "PlGenJ"),
    ("PlGenK", "PlGenK"),
    ("PlGenL", "PlGenL"),
    ("PlGenV", "PlGenV"),
    ("PlGenN", "PlGenN"),
    ("PlGenO", "PlGenO"),
    ("PlGenU", "PlGenU"),
    ("PlGenW", "PlGenW"),
    ("PlGenX", "PlGenX"),
    ("PlGenY", "PlGenY"),
];

/// The inputs and the status Lean's answer requires.
const ROWS: &[(&str, Expected)] = &[
    // A-M2: the `let rec` of a term macro of the file, lowercase and uppercase.
    (
        "pl_gen_rwletrec",
        Expected::GapAt(
            "#guard_msgs (drop error) in\nsyntax (name := f.go)",
            &[NOT_PLAIN, "GeneratedNameInDoubt", "f.go"],
        ),
    ),
    (
        "pl_gen_rwletrecup",
        Expected::GapAt(
            "#guard_msgs (drop error) in\nsyntax (name := F.Go)",
            &[NOT_PLAIN, "GeneratedNameInDoubt", "F.Go"],
        ),
    ),
    // Below a `where` function: the flag is asked at every level of the name (a gap without the
    // flag too: `goQ` is a written name of the file, so no fault changes this row).
    (
        "pl_gen_rwwhere",
        Expected::GapAt(
            "#guard_msgs (drop error) in\nsyntax (name := wh.goQ.goR)",
            &[NOT_PLAIN, "GeneratedNameInDoubt", "wh.goQ.goR"],
        ),
    ),
    // The namespace of the made constant.
    (
        "pl_gen_rwns",
        Expected::GapAt("open f.Go", &[NOT_PLAIN, "GeneratedNameInDoubt", "f.Go"]),
    ),
    // A tactic macro.
    (
        "pl_gen_rwtactic",
        Expected::GapAt(
            "#guard_msgs (drop error) in\nsyntax (name := g.goT)",
            &[NOT_PLAIN, "GeneratedNameInDoubt", "g.goT"],
        ),
    ),
    // Below the generated name of an instance (rule (b)'s doubt, so no fault changes this row).
    (
        "pl_gen_rwinst",
        Expected::GapAt(
            "#guard_msgs (drop error) in\nsyntax (name := instClBool.go)",
            &[NOT_PLAIN, "GeneratedNameInDoubt", "instClBool.go"],
        ),
    ),
    // Importers: the summary carries the flag (`f`, and `u` whose body a local rule rewrote).
    (
        "pl_gen_rwletrecimp",
        Expected::GapAt(
            "#guard_msgs (drop error) in\nsyntax (name := f.go)",
            &[NOT_PLAIN, "GeneratedNameInDoubt", "f.go"],
        ),
    ),
    (
        "pl_gen_rwbodyimp",
        Expected::GapAt(
            "#guard_msgs (drop error) in\nsyntax (name := u.go)",
            &[NOT_PLAIN, "GeneratedNameInDoubt", "u.go"],
        ),
    ),
    // A-M1: the parent a local rule rewrote, its field and its projection.
    (
        "pl_gen_rwparent",
        Expected::GapAt(
            "#guard_msgs (drop error) in\nsyntax (name := S.Glob)",
            &[NOT_PLAIN, "GeneratedNameInDoubt", "S.Glob"],
        ),
    ),
    (
        "pl_gen_rwproj",
        Expected::GapAt(
            "#guard_msgs (drop error) in\nsyntax (name := S.toBar)",
            &[NOT_PLAIN, "GeneratedNameInDoubt", "S.toBar"],
        ),
    ),
    // A-M1: the rule of a module the importer does not load.
    (
        "pl_gen_rwpriv",
        Expected::GapAt(
            "#guard_msgs (drop error) in\nsyntax (name := S.toRaw)",
            &[NOT_PLAIN, "GeneratedNameInDoubt", "S.toRaw"],
        ),
    ),
    // A-M1: a later declaration of the file, and a rule added by the same command.
    (
        "pl_gen_rwdecl",
        Expected::GapAt(
            "#guard_msgs (drop error) in\nstructure S.Glob",
            &[NOT_PLAIN, "GeneratedNameInDoubt", "S.Glob"],
        ),
    ),
    (
        "pl_gen_rwsame",
        Expected::GapAt(
            "#guard_msgs (drop error) in\nstructure S.Glob",
            &[NOT_PLAIN, "GeneratedNameInDoubt", "S.Glob"],
        ),
    ),
    // A `let rec` in a binder of a `variable` command: a root constant of the next definition.
    (
        "pl_gen_varletrec",
        Expected::GapAt(
            "#guard_msgs (drop error) in\nsyntax (name := goX)",
            &[NOT_PLAIN, "GeneratedNameInDoubt", "goX"],
        ),
    ),
    // `with_decl_name% N e`: the constants of `e` lie below `N`, whatever the definition's name.
    (
        "pl_gen_declname",
        Expected::GapAt(
            "#guard_msgs (drop error) in\nsyntax (name := Zed.go)",
            &[NOT_PLAIN, "GeneratedNameInDoubt", "Zed.go"],
        ),
    ),
    (
        "pl_gen_declnamens",
        Expected::GapAt(
            "open Yed N",
            &[NOT_PLAIN, "GeneratedNameInDoubt", "A.B.Yed"],
        ),
    ),
    (
        "pl_gen_declnamemac",
        Expected::GapAt(
            "#guard_msgs (drop error) in\nsyntax (name := Zed.go)",
            &[NOT_PLAIN, "GeneratedNameInDoubt", "Zed.go"],
        ),
    ),
    (
        "pl_gen_declnamenot",
        Expected::GapAt(
            "#guard_msgs (drop error) in\nsyntax (name := Zed.go)",
            &[NOT_PLAIN, "GeneratedNameInDoubt", "Zed.go"],
        ),
    ),
    // The template in a module the importer does not load.
    (
        "pl_gen_declnamepriv",
        Expected::GapAt(
            "#guard_msgs (drop error) in\nsyntax (name := Zed.go)",
            &[NOT_PLAIN, "GeneratedNameInDoubt", "Zed.go"],
        ),
    ),
    // A written `let rec` with a name of two components.
    (
        "pl_gen_letrecdot",
        Expected::GapAt(
            "#guard_msgs (drop error) in\nsyntax (name := q.a.b)",
            &[NOT_PLAIN, "GeneratedNameInDoubt", "q.a.b"],
        ),
    ),
    (
        "pl_gen_declnameimp",
        Expected::GapAt(
            "#guard_msgs (drop error) in\nsyntax (name := Zw.go)",
            &[NOT_PLAIN, "GeneratedNameInDoubt", "Zw.go"],
        ),
    ),
    // The `let rec` of a `variable` binder whose name the command does not show: the macro's
    // template computes it, writes it without hygiene, or hands it to another macro.
    (
        "pl_gen_varcode",
        Expected::GapAt(
            "#guard_msgs (drop error) in\nsyntax (name := S.go)",
            &[NOT_PLAIN, "GeneratedNameInDoubt", "S.go"],
        ),
    ),
    (
        "pl_gen_varhyg",
        Expected::GapAt(
            "#guard_msgs (drop error) in\nsyntax (name := goH)",
            &[NOT_PLAIN, "GeneratedNameInDoubt", "goH"],
        ),
    ),
    (
        "pl_gen_varhyg2",
        Expected::GapAt(
            "#guard_msgs (drop error) in\nsyntax (name := S.go)",
            &[NOT_PLAIN, "GeneratedNameInDoubt", "S.go"],
        ),
    ),
    (
        "pl_gen_varhygimp",
        Expected::GapAt(
            "#guard_msgs (drop error) in\nsyntax (name := goH)",
            &[NOT_PLAIN, "GeneratedNameInDoubt", "goH"],
        ),
    ),
    (
        "pl_gen_varrecimp",
        Expected::GapAt(
            "#guard_msgs (drop error) in\nsyntax (name := S.go)",
            &[NOT_PLAIN, "GeneratedNameInDoubt", "S.go"],
        ),
    ),
    // The rule comes after the `variable` command: the definition elaborates the binders again.
    (
        "pl_gen_varlate",
        Expected::GapAt(
            "#guard_msgs (drop error) in\nsyntax (name := S.go)",
            &[NOT_PLAIN, "GeneratedNameInDoubt", "S.go"],
        ),
    ),
    (
        "pl_gen_varlateimp",
        Expected::GapAt(
            "#guard_msgs (drop error) in\nsyntax (name := S.go)",
            &[NOT_PLAIN, "GeneratedNameInDoubt", "S.go"],
        ),
    ),
    // A control: a macro in a field changes no parent, the record stays.
    ("pl_gen_fieldmac", Expected::Known),
    // A macro whose code builds the node of `with_decl_name%` without writing the term: user
    // code in force from its definition on (rule E), so no name is concluded free after it.
    (
        "pl_gen_codenode",
        Expected::GapAt("open Lean in\nmacro \"bm! \"", &["UserCodeInForce"]),
    ),
    // A macro in a binder makes up the local `h` that `extends h.Foo` reads first: in the header
    // of the structure, and in a `variable` command.
    (
        "pl_gen_parentauto",
        Expected::GapAt(
            "#guard_msgs (drop error) in\nsyntax (name := R.a)",
            &[NOT_PLAIN, "GeneratedNameInDoubt", "R.a"],
        ),
    ),
    (
        "pl_gen_parentautovar",
        Expected::GapAt(
            "#guard_msgs (drop error) in\nsyntax (name := R.a)",
            &[NOT_PLAIN, "GeneratedNameInDoubt", "R.a"],
        ),
    ),
    // A control: a term elaborator of the file adds a constant under any name. Its definition is
    // user code in force already (rule E).
    (
        "pl_gen_rwelab",
        Expected::GapAt("elab \"mkd! \"", &["UserCodeInForce"]),
    ),
    // R1b-F1: a `_` element of a block registers no namespace. The name `Foo._bar` itself is a
    // named gap (rule (c)); `a_block_element_opens_no_namespace` compares the trees after it.
    (
        "pl_gen_mutunder",
        Expected::GapAt(
            "mutual\ndef Foo._bar",
            &[NOT_PLAIN, "GeneratedNameInDoubt", "A.Foo._bar"],
        ),
    ),
    // R1b-F2: a refused block runs nothing.
    ("pl_gen_mutrefused", Expected::Known),
    ("pl_gen_mutpreonly", Expected::Known),
    // R1b-F4: an element macro whose expansion is known.
    (
        "pl_gen_mutelem2",
        Expected::GapAt(
            "#guard_msgs (drop error) in\nsyntax (name := Lean.Lsp.R2.column)",
            &[NOT_PLAIN, "GeneratedNameInDoubt", "Lean.Lsp.R2.column"],
        ),
    ),
    // Third check round, R2A-2: a stored tactic (an `autoParam`) holds the macro; Lean runs it in
    // the declaration that uses it, whose text shows no macro.
    (
        "pl_gen_autopar",
        Expected::GapAt(
            "#guard_msgs (drop error) in\nsyntax (name := f.go)",
            &[NOT_PLAIN, "GeneratedNameInDoubt", "f.go"],
        ),
    ),
    (
        "pl_gen_autoparup",
        Expected::GapAt(
            "#guard_msgs (drop error) in\nsyntax (name := F.Go)",
            &[NOT_PLAIN, "GeneratedNameInDoubt", "F.Go"],
        ),
    ),
    (
        "pl_gen_autoparimp",
        Expected::GapAt(
            "#guard_msgs (drop error) in\nsyntax (name := f.go)",
            &[NOT_PLAIN, "GeneratedNameInDoubt", "f.go"],
        ),
    ),
    (
        "pl_gen_autofield",
        Expected::GapAt(
            "#guard_msgs (drop error) in\nsyntax (name := g.goC)",
            &[NOT_PLAIN, "GeneratedNameInDoubt", "g.goC"],
        ),
    ),
    (
        "pl_gen_autovar",
        Expected::GapAt(
            "#guard_msgs (drop error) in\nsyntax (name := S.go)",
            &[NOT_PLAIN, "GeneratedNameInDoubt", "S.go"],
        ),
    ),
    (
        "pl_gen_autohyg",
        Expected::GapAt(
            "#guard_msgs (drop error) in\nsyntax (name := f.goH)",
            &[NOT_PLAIN, "GeneratedNameInDoubt", "f.goH"],
        ),
    ),
    (
        "pl_gen_autotempl",
        Expected::GapAt(
            "#guard_msgs (drop error) in\nsyntax (name := goT)",
            &[NOT_PLAIN, "GeneratedNameInDoubt", "goT"],
        ),
    ),
    // R2A-3: without a macro, a written `let rec` and `with_decl_name% ?N`.
    (
        "pl_gen_autorec",
        Expected::GapAt(
            "#guard_msgs (drop error) in\nsyntax (name := goZ)",
            &[NOT_PLAIN, "GeneratedNameInDoubt", "goZ"],
        ),
    ),
    (
        "pl_gen_autodecl",
        Expected::GapAt(
            "#guard_msgs (drop error) in\nsyntax (name := B.Yed.match_1)",
            &[NOT_PLAIN, "GeneratedNameInDoubt", "B.Yed.match_1"],
        ),
    ),
    // R2A-1: `@[ext]` on a `where` or `let rec` theorem declares its `_iff`.
    (
        "pl_gen_letrecext",
        Expected::GapAt(
            "#guard_msgs (drop error) in\nsyntax (name := d.go_iff)",
            &[NOT_PLAIN, "GeneratedNameInDoubt", "d.go_iff"],
        ),
    ),
    (
        "pl_gen_letrecextup",
        Expected::GapAt(
            "#guard_msgs (drop error) in\nsyntax (name := D.Go_iff)",
            &[NOT_PLAIN, "GeneratedNameInDoubt", "D.Go_iff"],
        ),
    ),
    (
        "pl_gen_letrecextvar",
        Expected::GapAt(
            "#guard_msgs (drop error) in\nsyntax (name := goX_iff)",
            &[NOT_PLAIN, "GeneratedNameInDoubt", "goX_iff"],
        ),
    ),
    (
        "pl_gen_letrecextimp",
        Expected::GapAt(
            "#guard_msgs (drop error) in\nsyntax (name := d.go_iff)",
            &[NOT_PLAIN, "GeneratedNameInDoubt", "d.go_iff"],
        ),
    ),
    // R2b-F1 to F4: the constants the syntax commands declare and name themselves, and their
    // namespaces.
    ("pl_gen_catns", Expected::Known),
    ("pl_gen_catnsimp", Expected::Known),
    ("pl_gen_rootname", Expected::Known),
    ("pl_gen_rootabbr", Expected::Known),
    ("pl_gen_rootboth", Expected::Known),
    // Step S4w part B, package 3: the name under `_root_` adds no namespace below the current
    // one, so `open _root_.X` inside `namespace A` is the root's `X` (`resolveNamespace` asks
    // `A._root_.X` first: a wrong namespace of that name would hide the root's scoped `zzq`).
    ("pl_gen_rootopen", Expected::Known),
    ("pl_gen_genconst", Expected::Known),
    (
        "pl_gen_genreserved",
        Expected::GapAt(
            "#guard_msgs (drop error) in\nsyntax (name := termFoo.eq_1)",
            &[NOT_PLAIN, "GeneratedNameInDoubt", "termFoo.eq_1"],
        ),
    ),
    (
        "pl_gen_syntaxunder",
        Expected::GapAt(
            "syntax (name := Bar._b)",
            &[NOT_PLAIN, "GeneratedNameInDoubt", "Bar._b"],
        ),
    ),
    // Two parts of one command.
    (
        "pl_gen_gensame",
        Expected::GapAt(
            "#guard_msgs (drop error) in\nboth!",
            &[NOT_PLAIN, "GeneratedNameInDoubt", "termFoo.eq_1"],
        ),
    ),
    (
        "pl_gen_macdefs",
        Expected::GapAt(
            "#guard_msgs (drop error) in\nboth!",
            &[NOT_PLAIN, "GeneratedNameInDoubt", "ff.match_1"],
        ),
    ),
    // Step S4w part B, package 3 (the parts in Lean's order): the category's `foocat.quot`
    // and its namespace stand before the `open foocat Foo` of the same command, the `open`
    // is not refused, and the file is known to the end with Lean's trees (`Foo`'s scoped
    // `zzq` is a token). Before the step the tracker refused the `open` and the state was
    // the gap `ElabCommandEffectUnknown`.
    ("pl_gen_gencat", Expected::Known),
    // Found by the hunt: the matcher of a `variable` binder.
    (
        "pl_gen_varmatch",
        Expected::GapAt(
            "#guard_msgs (drop error) in\nsyntax (name := match_1)",
            &[NOT_PLAIN, "GeneratedNameInDoubt", "match_1"],
        ),
    ),
    // Found while repairing: the namespace of such a `let rec`; a control, `autoParam` as an
    // identifier (user code in force before this round too).
    (
        "pl_gen_varletrecns",
        Expected::GapAt("open Nq", &[NOT_PLAIN, "GeneratedNameInDoubt", "Nq"]),
    ),
    (
        "pl_gen_autodef",
        Expected::GapAt("def foo", &["UserCodeInForce", "autoParam"]),
    ),
];

fn differences(frontend_of: &dyn Fn(Vec<ModuleSummary>) -> Frontend) -> Vec<String> {
    let mut out = Vec::new();
    let summaries = module_summaries(MODULES, frontend_of, &mut out);
    let frontend = frontend_of(summaries);
    for &(id, exp) in ROWS {
        out.extend(row_differences(&frontend, id, exp));
    }
    out
}

#[test]
fn rewritten_declarations_follow_lean() {
    let out = differences(&|s| Frontend::new(layered(s)));
    assert!(out.is_empty(), "differences:\n{}", out.join("\n"));
}

/// Finding R1b-F1: every tree of `pl_gen_mutunder` is Lean's, also after the gap at the block:
/// `open Foo` in `A` opens the root `Foo` alone, so the scoped token of `A.Foo` is no token at
/// the `example`, while `A.Goo` of the block's `def Goo.bar` is a namespace.
fn block_element_differences(frontend: &Frontend) -> Vec<String> {
    all_tree_differences(frontend, "pl_gen_mutunder")
}

/// The trees of a whole file against Lean's, also after a gap.
fn all_tree_differences(frontend: &Frontend, id: &str) -> Vec<String> {
    let text = read(&dir().join("use").join(format!("{id}.lean")));
    let mut config = FileConfig::plain(&format!("{id}.lean"));
    config.main_module = Name::mk_simple(id);
    let run = frontend.parse_file(&text, &config);
    let mut out = Vec::new();
    let gold = dir().join("gold").join(format!("{id}.jsonl"));
    compare_trees(id, &run, &gold, None, &mut out);
    out
}

/// Finding R2b-F6: `syntax (name := Bar._b)` opens the namespace `Bar`: every tree after the gap
/// at the command is Lean's.
#[test]
fn a_named_syntax_opens_its_namespace() {
    let frontend = Frontend::new(layered(Vec::new()));
    let out = all_tree_differences(&frontend, "pl_gen_syntaxunder");
    assert!(out.is_empty(), "differences:\n{}", out.join("\n"));
}

#[test]
fn a_block_element_opens_no_namespace() {
    let out = block_element_differences(&Frontend::new(layered(Vec::new())));
    assert!(out.is_empty(), "differences:\n{}", out.join("\n"));
}

/// The summary fields of formats 23 to 26 are filled, survive the JSON form, and a summary without
/// one is read on the wide side: the importer's control below a definition that no macro touches
/// is then a named gap.
#[test]
fn the_rewritten_fields_survive_the_summary() {
    let mut text = String::from("section\n");
    text.push_str("variable (h : Fin (let rec goX : Nat → Nat := fun n => n; goX 1))\nend\n");
    text.push_str(&read(&dir().join("src").join("PlGenH.lean")));
    text.push_str("private def pf : Nat := recm! go\n");
    text.push_str("def w : Nat := with_decl_name% Zw (1)\n");
    let mut config = FileConfig::plain("PlGenH.lean");
    config.main_module = Name::mk_simple("PlGenH");
    let run = Frontend::new(layered(Vec::new())).parse_file(&text, &config);
    let summary = ModuleSummary::of_run(&run);
    let names = |l: &Option<Vec<Name>>| -> Vec<String> {
        let l = l.as_ref().expect("the summary records the names");
        l.iter().map(Name::to_string).collect()
    };
    // `g0` and `G0` stand before the rule and use no macro; a private name by its user name;
    // `Zw`: the name a `with_decl_name%` sets.
    assert_eq!(names(&summary.rewritten), ["F", "Zw", "f", "pf", "w"]);
    // The `let rec` of the `variable` command, and the mark (the anonymous name) of the
    // templates that take a name from an antiquotation.
    assert_eq!(names(&summary.variable_let_recs), ["[anonymous]", "goX"]);
    let json = summary.to_json().expect("the summary is written");
    let back = ModuleSummary::from_json(&json).expect("the summary is read");
    assert_eq!(back, summary);
    let importer = |s: ModuleSummary| {
        let text = "import PlGenH\nsyntax (name := g0.go) \"zzC\" : term\n";
        let mut config = FileConfig::plain("Imp.lean");
        config.main_module = Name::mk_simple("Imp");
        let run = Frontend::new(layered(vec![s])).parse_file(text, &config);
        plain_support::gap_of(&run).map(|g| format!("{g:?}"))
    };
    assert_eq!(importer(summary.clone()), None);
    let mut without = summary.clone();
    without.rewritten = None;
    let mut unnamed = summary.clone();
    unnamed.variable_let_recs = None;
    let mut unstored = without.clone();
    unstored.rewritten = summary.rewritten.clone();
    unstored.stored_tactics = None;
    assert_eq!(summary.stored_tactics, Some(StoredTactic::None));
    for s in [without, unnamed, unstored] {
        let gap = importer(s).expect("a gap");
        assert!(gap.contains("GeneratedNameInDoubt"), "{gap}");
    }
}

/// Format 27 (ninth run): a touched set reached through open declarations below a rewritten
/// definition is written as names while it stands for at most 4,096 of them, as a pattern above
/// that, survives the JSON form, and the importer's status is the same either way.
#[test]
fn touched_patterns_survive_the_summary() {
    let summary = |opens: usize| {
        let mut text = String::from(
            "macro \"recm! \" i:ident : term => `(let rec $i : Nat → Nat := fun n => n; $i 1)\n\
             def W : Nat := recm! go\ndef q : Nat := 1\nnamespace W\nend W\n",
        );
        for i in 0..opens {
            text.push_str(&format!("namespace N{i}\nend N{i}\n"));
        }
        text.push_str("open W\n");
        for i in 0..opens {
            text.push_str(&format!("open N{i}\n"));
        }
        text.push_str("attribute [ext] q\n");
        let mut config = FileConfig::plain("Touch.lean");
        config.main_module = Name::mk_simple("Touch");
        let run = Frontend::new(layered(Vec::new())).parse_file(&text, &config);
        let summary = ModuleSummary::of_run(&run);
        let json = summary.to_json().expect("the summary is written");
        assert_eq!(ModuleSummary::from_json(&json).as_ref(), Ok(&summary));
        summary
    };
    let importer = |s: &ModuleSummary, name: &str| {
        // The file itself ends in a gap (its `open`s are in doubt), which every importer would
        // carry: here only what the touched names give is asked.
        let mut s = s.clone();
        s.status = SummaryStatus::Complete;
        let text = format!("import Touch\nsyntax (name := {name}) \"zzC\" : term\n");
        let mut config = FileConfig::plain("Imp.lean");
        config.main_module = Name::mk_simple("Imp");
        let run = Frontend::new(layered(vec![s])).parse_file(&text, &config);
        plain_support::gap_of(&run).map(|g| format!("{g:?}"))
    };
    let deep = Name::dotted("W.N0.N2.N4.q");
    for (opens, patterns) in [(5, 0), (13, 1)] {
        let s = summary(opens);
        assert_eq!(s.touched_patterns.len(), patterns, "{opens} opens");
        let touched = s.touched.as_ref().expect("the summary records the names");
        assert_eq!(
            touched.contains(&deep),
            patterns == 0,
            "{touched:?} {:?}",
            s.rewritten
        );
        assert!(touched.len() < 4_096, "{}", touched.len());
        for name in ["q.foo", "W.N0.N2.N4.q.foo"] {
            let gap = importer(&s, name).expect("a gap");
            assert!(gap.contains("GeneratedNameInDoubt"), "{gap}");
        }
        assert_eq!(importer(&s, "zzz.foo"), None);
    }
}

/// The planted faults, each the behaviour before the repair: caught by its rows, and every other
/// row untouched.
#[cfg(feature = "instrument-faults")]
#[test]
fn rewritten_names_faults_are_caught() {
    use oxilean_syntax::frontend::FrontendFault;
    let rewritten = [
        "pl_gen_rwletrec",
        "pl_gen_rwletrecup",
        "pl_gen_rwns",
        "pl_gen_rwtactic",
        "pl_gen_rwletrecimp",
        "pl_gen_rwbodyimp",
        "pl_gen_rwparent",
        "pl_gen_rwproj",
        "pl_gen_rwpriv",
        "pl_gen_rwdecl",
        "pl_gen_rwsame",
        "pl_gen_parentauto",
        "pl_gen_autotempl",
    ];
    let mut wrong = Vec::new();
    for (fault, caught) in [
        (FrontendFault::RewrittenTextRead, &rewritten[..]),
        (
            FrontendFault::VariableLetRecsDropped,
            &[
                "pl_gen_varletrec",
                "pl_gen_varcode",
                "pl_gen_varhyg",
                "pl_gen_varhyg2",
                "pl_gen_varhygimp",
                "pl_gen_varrecimp",
                "pl_gen_varlate",
                "pl_gen_varlateimp",
                "pl_gen_parentautovar",
                "pl_gen_autopar",
                "pl_gen_autoparup",
                "pl_gen_autoparimp",
                "pl_gen_autofield",
                "pl_gen_autovar",
                "pl_gen_autotempl",
                "pl_gen_autorec",
                "pl_gen_letrecextvar",
                "pl_gen_varletrecns",
            ][..],
        ),
        (FrontendFault::RootAuxOff, &["pl_gen_varmatch"][..]),
        (
            FrontendFault::DeclNameTermIgnored,
            &[
                "pl_gen_declname",
                "pl_gen_declnamens",
                "pl_gen_declnamemac",
                "pl_gen_declnamenot",
                "pl_gen_declnamepriv",
                "pl_gen_declnameimp",
                "pl_gen_autodecl",
            ][..],
        ),
        (
            FrontendFault::StoredTacticsIgnored,
            &[
                "pl_gen_autopar",
                "pl_gen_autoparup",
                "pl_gen_autoparimp",
                "pl_gen_autofield",
                "pl_gen_autovar",
                "pl_gen_autotempl",
                "pl_gen_autorec",
                "pl_gen_autodecl",
            ][..],
        ),
        (
            FrontendFault::LetRecIffFree,
            &[
                "pl_gen_letrecext",
                "pl_gen_letrecextup",
                "pl_gen_letrecextvar",
                "pl_gen_letrecextimp",
            ][..],
        ),
        (
            FrontendFault::SyntaxRootKept,
            // The other inputs get the namespace from the handler's constant too: since step
            // S4w part B, package 3 (the parts in Lean's order) also `pl_gen_rootboth`, whose
            // `open X Foo` of the same command is elaborated behind the handler's constant.
            // `pl_gen_rootopen` tells by the namespace the fault adds (`A._root_.X`, which
            // `open _root_.X` inside `namespace A` then takes instead of the root's).
            &["pl_gen_rootopen"][..],
        ),
        (
            FrontendFault::HandlerConstantsHidden,
            // `pl_gen_macdefs` left this list with step S4w part B, package 3 (rule G2-1):
            // the handler of the `syntax` part reads the tracker of its moment, which holds
            // the first part's `ff`, so the doubt about `ff.match_1` answers without the
            // constants this fault hides.
            &[
                "pl_gen_catns",
                "pl_gen_catnsimp",
                "pl_gen_genconst",
                "pl_gen_genreserved",
                "pl_gen_gensame",
                "pl_gen_gencat",
            ][..],
        ),
        (
            FrontendFault::RefusedBlockRuns,
            &["pl_gen_mutrefused", "pl_gen_mutpreonly"][..],
        ),
        // Finding R1b-F4: the two inputs of the block's namespace no fault was run on.
        (
            FrontendFault::MutualElementsNamespaced,
            &["pl_gen_mutrefused", "pl_gen_mutpreonly", "pl_gen_mutelem2"][..],
        ),
        (FrontendFault::BlockElementNamespaces, &[][..]),
    ] {
        let mut out = Vec::new();
        let make = |s| Frontend::new(layered(s)).with_fault(fault);
        let frontend = make(module_summaries(MODULES, &make, &mut out));
        for &(id, exp) in ROWS {
            let d = row_differences(&frontend, id, exp);
            if d.is_empty() == caught.contains(&id) {
                wrong.push(format!("{fault:?} on {id}: {d:?}"));
            }
        }
        let block = !block_element_differences(&frontend).is_empty();
        assert_eq!(
            block,
            matches!(
                fault,
                FrontendFault::BlockElementNamespaces | FrontendFault::MutualElementsNamespaced
            ),
            "{fault:?} on the trees of the block"
        );
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Real Lean builds the modules and answers every file again (skipped without its binary).
#[test]
fn rewritten_names_fixtures_regenerate() {
    let Some(lean) = std::env::var_os(common::ENV_LEAN_BIN).filter(|l| !l.is_empty()) else {
        eprintln!("skipped: {} is not set", common::ENV_LEAN_BIN);
        return;
    };
    let ids: Vec<&str> = ROWS.iter().map(|(id, _)| *id).collect();
    regenerate(&lean, "w11-s4v-rewritten", MODULES, &ids);
}
