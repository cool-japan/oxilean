//! **Batteries' `alias` of a description constant** (wave W11, step S4b, entry 6), checked
//! against real Lean.
//!
//! `alias inProject := Batteries.Linter.inProject` (`Batteries/Linter/Frontend.lean`, line
//! 455) declares a constant with the type of its target, here `ParserDescr`
//! (`Batteries/Tactic/Alias.lean`, lines 166-231); a `syntax` naming the alias builds the
//! target's parser. The handler [`oxilean_syntax::command::pdef::decl_alias`] ports that for
//! description targets.
//!
//! The fixtures (`tests/fixtures/frontend/batteries_alias/`): `src/Batteries/CodeAction/
//! Deprecated.lean` and `src/Batteries/Tactic/Alias.lean`, verbatim copies of Batteries' files at
//! the pinned commit (they import toolchain modules only); `src/AliasT/Decl.lean`, a declaring
//! module with aliases of a `ParserDescr` (plain, `@[deprecated]`, `private`), of a
//! `TrailingParserDescr`, of a `Nat`, an alias resolved by the second attempt of
//! `realizeAliasTarget` (`alias AliasT.inR := inP` at the root) and `syntax` commands naming
//! them; the importers `use/u_use.lean` (the aliases named from another module, `#check` of
//! their types), `use/u_ns.lean` (an alias of an imported alias, an unknown target: Lean's
//! error) and `use/u_attr.lean` (a parser attribute on an alias: a named gap of the port, step
//! S4c, generator `handover/w11-s4c-work/alias/gen-alias-attr.sh`); `use/u_gen_*.lean`, aliases
//! under names Lean refuses although the port's declaration set lacks them (step S4v, fourth
//! run, generator `handover/w11-s4v-work/i10/gen-alias-gen.sh`); `use/u_template*.lean`, an `alias`
//! in a macro's template (step S4w, part B; `lean/` only). Real Lean built the three modules with `lean -o` and answered every file with
//! `goldparse` of `gold-tools-v2` (`gold-src/…`, `gold/<id>.jsonl`, `stats.seconds` removed) and
//! with `lean` (`lean/<id>.txt`). The generator is `handover/w11-s4b-work/alias/gen-alias.sh` of
//! the corpus directory; [`alias_fixtures_regenerate`] runs the same commands when
//! `OXILEAN_LEAN_BIN` is set (and `goldparse` when `OXILEAN_GOLDPARSE_BIN` is set, with the
//! toolchain's `lib/lean` in the caller's `LEAN_PATH`).

#[path = "common/mod.rs"]
mod common;

use oxilean_syntax::canon::print;
use oxilean_syntax::frontend::layered::{Layered, ModuleSource};
use oxilean_syntax::frontend::summary::ModuleSummary;
use oxilean_syntax::frontend::toolchain::Toolchain;
use oxilean_syntax::frontend::{FileConfig, FileOutput, Frontend};
use oxilean_syntax::name::Name;
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/frontend/batteries_alias")
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The declaring modules in import order (path below `src/` without `.lean`, module name).
const MODULES: &[(&str, &str)] = &[
    (
        "Batteries/CodeAction/Deprecated",
        "Batteries.CodeAction.Deprecated",
    ),
    ("Batteries/Tactic/Alias", "Batteries.Tactic.Alias"),
    ("AliasT/Decl", "AliasT.Decl"),
];

const IMPORTERS: &[&str] = &["u_ns", "u_use"];

/// The importers whose effect the port names as a gap (compared up to it): `u_attr`, a parser
/// attribute on an alias (finding B3 of the S4b review).
const GAP_IMPORTERS: &[&str] = &["u_attr"];

/// The `module` importers of the `meta` marks of aliases (step S4d, entry 5 (ii); real Lean's
/// answers from the probe `handover/w11-s4d-work/probe-meta-alias/fx` of the corpus directory,
/// made with the same commands as the generator): `use/u_meta.lean` (an alias of a run-time
/// description, of a `meta` one, and one inside `public meta section`, each named by a
/// `syntax`) and `use/u_meta_mod.lean` (`public meta alias` of a run-time description).
const META_IMPORTERS: &[&str] = &["u_meta", "u_meta_mod"];

/// Step S4v, fourth run: the alias site's `checkNotAlreadyDeclared` (`Batteries/Tactic/Alias.lean`,
/// lines 190 and 208: `mkDeclName`, then the check). Each importer declares a free alias first
/// (real Lean registers it: the `#`-command naming it parses) and then an alias that real Lean
/// refuses (`lean/<id>.txt`): `GS.rec` below a structure of the file and `dm.match_1` below a
/// definition with a match ("has already been declared"), the reserved name `Nat.pred.eq_def`
/// ("is a reserved name"), the inherited field `GP.x` ("structure `GP` has field `x`"), and the
/// other form of a name both ways ("a private declaration `pv`", "a non-private declaration
/// `pb`"). Run under the opt-in, the declaring modules too (the closure's
/// `@[code_action_provider]` makes the header rule E's gap otherwise, [`rule_e_gap`]). The port: the named gap `GeneratedNameInDoubt` at the
/// refused alias where Lean's answer rests on a name the port's set lacks, Lean's refusal
/// (nothing entered, every tree Lean's) where the other form is a constant of the file.
/// `None`: no gap (under the opt-in: no gap but the assumption `UserCodeAssumed`), every tree
/// Lean's. The third field: the command (by its first characters) where the port must give
/// Lean's refusal as its message. CHANGED in the sixth run of the step (point 3): in
/// `u_gen_priv` and `u_gen_privrev` the refusal rests on a constant of the FILE (`private def
/// pv`, `def pb`), which the port holds whether Lean accepted it or refused it; after a
/// refused first declaration Lean accepts the second (real Lean:
/// `plain/use/pl_gen_redecl.lean`), so the alias is the named gap
/// (`DoubtRule::Redeclared`) with Lean's refusal as its message. Before that run
/// `u_gen_priv` had its gap at the later `syntax` (`UndecidedParserName`) and
/// `u_gen_privrev` had none.
type GenRow = (
    &'static str,
    Option<(&'static str, &'static [&'static str])>,
    Option<(&'static str, &'static str)>,
);
/// The words of the gap of a second declaration of a name of the file.
const REDECLARED: &str = "Lean refused one of the two declarations";

const GEN_IMPORTERS: &[GenRow] = &[
    (
        "u_gen_rec",
        Some(("alias GS.rec", &["GeneratedNameInDoubt", "GS.rec"])),
        None,
    ),
    (
        "u_gen_match",
        Some(("alias dm.match_1", &["GeneratedNameInDoubt", "dm.match_1"])),
        None,
    ),
    (
        "u_gen_reserved",
        Some((
            "alias Nat.pred.eq_def",
            &["GeneratedNameInDoubt", "Nat.pred.eq_def", "reserved"],
        )),
        None,
    ),
    (
        "u_gen_field",
        Some(("alias GP.x", &["GeneratedNameInDoubt", "GP.x"])),
        None,
    ),
    (
        "u_gen_priv",
        Some(("alias pv :=", &["GeneratedNameInDoubt", "pv", REDECLARED])),
        Some((
            "alias pv :=",
            "a private declaration 'pv' has already been declared",
        )),
    ),
    (
        "u_gen_privrev",
        Some((
            "private alias pb :=",
            &["GeneratedNameInDoubt", "pb", REDECLARED],
        )),
        Some((
            "private alias pb :=",
            "a non-private declaration 'pb' has already been declared",
        )),
    ),
];

fn layered(summaries: Vec<ModuleSummary>) -> Arc<dyn ModuleSource> {
    let toolchain = Toolchain::shipped().expect("the shipped toolchain builds");
    Arc::new(Layered::new(toolchain, summaries).expect("the summaries layer"))
}

/// Rule E (step S4i): the stand-in `Batteries.CodeAction.Deprecated` applies `@[code_action_provider]`, whose row in the door table is `R` (`Lean.Server.codeActionProviderExt`; Lean evaluates the tagged constant at server request time, `Lean/Server/CodeActions/Basic.lean:110-130`): the state is the gap
/// `UserCodeInForce` from there on, in the module and in every importer. The rules under test
/// are unchanged: the trees after the gap are still compared with Lean's.
fn rule_e_gap(cause: &str) -> bool {
    common::is_rule_e_attribute_gap(cause, &["code_action_provider"])
}

/// One difference between the driver and real Lean.
type Difference = (String, String);

/// Compares one run with its gold file: the trees, and no state gap.
fn compare(id: &str, run: &FileOutput, gold: &Path, out: &mut Vec<Difference>) {
    let records: Vec<serde_json::Value> = read(gold)
        .lines()
        .map(|l| serde_json::from_str(l).expect("a gold record"))
        .collect();
    let commands = records.get(1..).unwrap_or_default();
    let ran: Vec<_> = run
        .commands
        .iter()
        .filter(|c| !c.output.syntax.is_of_kind(oxilean_syntax::api::eoi_kind()))
        .collect();
    if commands.len() != ran.len() {
        out.push((
            id.to_owned(),
            format!("commands: lean {}, ours {}", commands.len(), ran.len()),
        ));
    }
    if run
        .header
        .after
        .unknown
        .as_ref()
        .is_some_and(|g| !rule_e_gap(&format!("{:?}", g.cause)))
    {
        out.push((
            id.to_owned(),
            format!("header: {:?}", run.header.after.unknown),
        ));
    }
    for (i, (c, step)) in commands.iter().zip(ran.iter()).enumerate() {
        let tree = c["tree"].as_str().unwrap_or_default();
        let printed = print(&step.output.syntax);
        if printed != tree {
            out.push((
                id.to_owned(),
                format!("c{i}: tree\nours {printed}\nlean {tree}"),
            ));
        }
        if let Some(gap) = step
            .after
            .unknown
            .as_ref()
            .filter(|g| !rule_e_gap(&format!("{:?}", g.cause)))
        {
            out.push((id.to_owned(), format!("c{i}: {gap:?}")));
        }
    }
}

/// The `deriving Inhabited` clause of the stand-in `Batteries.Tactic.Alias`'s `inductive
/// AliasInfo` (as in Batteries).
const FOREIGN_DERIVING: &str = "deriving Inhabited\n";

/// The summary of the stand-in `Batteries.Tactic.Alias` with its clause [`FOREIGN_DERIVING`]
/// blanked: since step S4o an instance of a toolchain class at a user type is foreign whatever
/// its arguments (the class-head rule, finding N1 of the narrow check of S4n), so every
/// definition of an importer would be in doubt (the wide side; pinned by
/// `the_alias_module_records_its_derived_instance`). The rules under test here (the alias rule,
/// the `meta` marks, the importers' use of aliases) are run over the module without it; the
/// module itself is compared with Lean's answers on its real text. It stays after step S4p's
/// class table: `Inhabited` is not narrowed (toolchain instances with a variable head at its
/// top priority, the argument in the crate-private module `frontend::instances`).
fn alias_plain_summary(frontend: &Frontend, text: &str, config: &FileConfig) -> ModuleSummary {
    assert!(
        text.contains(FOREIGN_DERIVING),
        "the fixture's deriving clause"
    );
    let run = frontend.parse_file(&text.replacen(FOREIGN_DERIVING, "\n", 1), config);
    ModuleSummary::of_run(&run)
}

/// Step S4o: the real stand-in records the instance its `deriving Inhabited` clause makes as a
/// foreign instance for its importers (the class `Inhabited` is the toolchain's).
#[test]
fn the_alias_module_records_its_derived_instance() {
    // The summary of the module before it (`Batteries.CodeAction.Deprecated`, its import).
    let (summaries, _, _) = runs(&|s| Frontend::new(layered(s)));
    let before: Vec<ModuleSummary> = summaries.into_iter().take(1).collect();
    let frontend = Frontend::new(layered(before));
    let text = read(&dir().join("src/Batteries/Tactic/Alias.lean"));
    let mut config = FileConfig::plain("Batteries/Tactic/Alias.lean");
    config.main_module = Name::dotted("Batteries.Tactic.Alias");
    let summary = ModuleSummary::of_run(&frontend.parse_file(&text, &config));
    let recorded = summary.foreign_instances.unwrap_or_default();
    assert!(
        recorded
            .iter()
            .any(|i| i.contains("deriving` clause of a type") && i.contains("Inhabited")),
        "{recorded:?}"
    );
}

/// The runs of the declaring modules (each over the summaries of the ones before it) and of the
/// importers, with every difference from real Lean; `frontend_of` makes the driver.
fn runs(
    frontend_of: &dyn Fn(Vec<ModuleSummary>) -> Frontend,
) -> (
    Vec<ModuleSummary>,
    Vec<(String, FileOutput)>,
    Vec<Difference>,
) {
    let mut out = Vec::new();
    let mut summaries = Vec::new();
    for (path, module) in MODULES {
        let frontend = frontend_of(summaries.clone());
        let text = read(&dir().join("src").join(format!("{path}.lean")));
        let mut config = FileConfig::plain(&format!("{path}.lean"));
        config.main_module = Name::dotted(module);
        let run = frontend.parse_file(&text, &config);
        compare(
            module,
            &run,
            &dir().join("gold-src").join(format!("{path}.jsonl")),
            &mut out,
        );
        if *module == "Batteries.Tactic.Alias" {
            summaries.push(alias_plain_summary(&frontend, &text, &config));
        } else {
            summaries.push(ModuleSummary::of_run(&run));
        }
    }
    let frontend = frontend_of(summaries.clone());
    let mut importer_runs = Vec::new();
    for id in IMPORTERS {
        let text = read(&dir().join("use").join(format!("{id}.lean")));
        let mut config = FileConfig::plain(&format!("{id}.lean"));
        config.main_module = Name::mk_simple(id);
        let run = frontend.parse_file(&text, &config);
        compare(
            id,
            &run,
            &dir().join("gold").join(format!("{id}.jsonl")),
            &mut out,
        );
        importer_runs.push(((*id).to_owned(), run));
    }
    (summaries, importer_runs, out)
}

/// **The gate**: the two Batteries modules, the declaring module and the importers, read from
/// text, give real Lean's trees with no state gap (every `syntax` naming an alias builds the
/// target's parser, here and in the importers).
#[test]
fn aliases_of_descriptions_equal_real_lean() {
    let (_, _, d) = runs(&|s| Frontend::new(layered(s)));
    assert!(d.is_empty(), "{d:#?}");
}

/// `@[term_parser] alias myAQ := myAP` (`use/u_attr.lean`): Batteries applies the attributes to
/// the new constant (`Term.applyAttributes`, `Batteries/Tactic/Alias.lean`, line 217), so real
/// Lean registers the description as a term parser (`#check myap!` reads the token). The port
/// does not build that registration: the alias is the named gap `CommandNotImplemented`, every
/// tree before it is real Lean's (finding B3 of the S4b review).
#[test]
fn a_parser_attribute_on_an_alias_is_a_named_gap() {
    let (summaries, _, _) = runs(&|s| Frontend::new(layered(s)));
    let frontend = Frontend::new(layered(summaries));
    let id = "u_attr";
    let text = read(&dir().join("use").join(format!("{id}.lean")));
    let run = frontend.parse_file(&text, &FileConfig::plain(&format!("{id}.lean")));
    let gold = read(&dir().join("gold").join(format!("{id}.jsonl")));
    let trees: Vec<String> = gold
        .lines()
        .skip(1)
        .map(|l| {
            let v: serde_json::Value = serde_json::from_str(l).expect("a gold record");
            v["tree"].as_str().unwrap_or_default().to_owned()
        })
        .collect();
    for (i, step) in run.commands.iter().take(2).enumerate() {
        assert_eq!(Some(&print(&step.output.syntax)), trees.get(i), "c{i}");
    }
    // Rule E (step S4i): the closure's `@[code_action_provider]` makes the header the first
    // gap ([`rule_e_gap`]), so the alias's own gap (`CommandNotImplemented` at c1, "term_parser")
    // is behind it; the trees before it are still Lean's (above).
    let gap = run.commands.last().and_then(|c| c.after.unknown.clone());
    let gap = gap.expect("the alias is a gap");
    assert_eq!(gap.command_index, None);
    assert!(rule_e_gap(&format!("{:?}", gap.cause)), "{gap:?}");
    // Real Lean registered it: the third command reads the alias's token.
    assert!(trees.get(2).is_some_and(|t| t.contains("(myAP \"myap!\")")));
}

/// Runs one importer of [`META_IMPORTERS`] over the summaries of the declaring modules.
fn run_meta_importer(id: &str, frontend_of: &dyn Fn(Vec<ModuleSummary>) -> Frontend) -> FileOutput {
    let (summaries, _, _) = runs(frontend_of);
    let frontend = frontend_of(summaries);
    let text = read(&dir().join("use").join(format!("{id}.lean")));
    let mut config = FileConfig::plain(&format!("{id}.lean"));
    config.main_module = Name::mk_simple(id);
    frontend.parse_file(&text, &config)
}

/// The messages of command `i` of a run.
fn messages_of(run: &FileOutput, i: usize) -> Vec<String> {
    run.commands
        .get(i)
        .map(|c| c.effect_messages.iter().map(|m| m.data.clone()).collect())
        .unwrap_or_default()
}

/// **The `meta` mark of an alias** (`Batteries/Tactic/Alias.lean`, lines 183-185: `computeKind
/// := if isMarkedMeta env name then .meta else declMods.computeKind`). In the `module` file
/// `use/u_meta.lean` real Lean refuses a `syntax` naming the alias of a run-time description
/// (c3) and the alias written inside `public meta section` (c9: `elabModifiers` reads the
/// alias's own modifiers only), and accepts the alias of a `meta` description (c6): the port
/// gives every tree and both refusals (`lean/u_meta.txt`) with no state gap.
#[test]
fn alias_meta_marks_equal_real_lean() {
    let run = run_meta_importer("u_meta", &|s| Frontend::new(layered(s)));
    let mut d = Vec::new();
    compare("u_meta", &run, &dir().join("gold/u_meta.jsonl"), &mut d);
    assert!(d.is_empty(), "{d:#?}");
    let lean = read(&dir().join("lean/u_meta.txt"));
    for (i, name) in [(3, "runQ"), (9, "secQ")] {
        let text = format!(
            "Declaration `{name}` must be marked or imported as `meta` to be used as parser"
        );
        assert!(lean.contains(&text), "{lean}");
        assert!(
            messages_of(&run, i).iter().any(|m| m.contains(&text)),
            "c{i}: {:?}",
            messages_of(&run, i)
        );
    }
    assert!(
        messages_of(&run, 6).is_empty(),
        "{:?}",
        messages_of(&run, 6)
    );
}

/// `public meta alias metaR := runD` (`use/u_meta_mod.lean`): Lean marks the alias `meta`, its
/// `compileDecl (logErrors := false)` fails without a message, and the `syntax` naming it does
/// not register (`lean/u_meta_mod.txt`: "(interpreter) unknown declaration 'termX3_'"). The
/// port does not build an alias without code: the named gap `CommandNotImplemented` at the
/// alias (c2), every tree before it real Lean's.
#[test]
fn a_meta_alias_of_a_run_time_target_is_a_named_gap() {
    let run = run_meta_importer("u_meta_mod", &|s| Frontend::new(layered(s)));
    let gold = read(&dir().join("gold/u_meta_mod.jsonl"));
    let trees: Vec<String> = gold
        .lines()
        .skip(1)
        .map(|l| {
            let v: serde_json::Value = serde_json::from_str(l).expect("a gold record");
            v["tree"].as_str().unwrap_or_default().to_owned()
        })
        .collect();
    for (i, step) in run.commands.iter().take(3).enumerate() {
        assert_eq!(Some(&print(&step.output.syntax)), trees.get(i), "c{i}");
    }
    // Rule E (step S4i): the header is the first gap ([`rule_e_gap`]); the alias's own gap
    // (`CommandNotImplemented` at c2, "meta alias") is behind it.
    let gap = run.commands.last().and_then(|c| c.after.unknown.clone());
    let gap = gap.expect("the alias is a gap");
    assert_eq!(gap.command_index, None);
    assert!(rule_e_gap(&format!("{:?}", gap.cause)), "{gap:?}");
    assert!(read(&dir().join("lean/u_meta_mod.txt")).contains("unknown declaration 'termX3_'"));
}

/// The planted fault `AliasMetaMarkIgnored` (every alias a compile-time constant): the port
/// accepts the `syntax` commands naming `runQ` and `secQ`, so the `#check` rows of `u_meta`
/// that real Lean reads as applications (c12, c13) differ, and `u_meta_mod` has no gap.
#[cfg(feature = "instrument-faults")]
#[test]
fn planted_alias_meta_mark_ignored_is_caught() {
    use oxilean_syntax::frontend::FrontendFault;
    let faulty = |s| Frontend::new(layered(s)).with_fault(FrontendFault::AliasMetaMarkIgnored);
    let run = run_meta_importer("u_meta", &faulty);
    let mut d = Vec::new();
    compare("u_meta", &run, &dir().join("gold/u_meta.jsonl"), &mut d);
    eprintln!("AliasMetaMarkIgnored: {d:#?}");
    let rows: Vec<&str> = d.iter().filter_map(|(_, m)| m.split(':').next()).collect();
    assert_eq!(rows, vec!["c12", "c13"], "{d:#?}");
    let run = run_meta_importer("u_meta_mod", &faulty);
    // No gap but rule E's header gap (step S4i, [`rule_e_gap`]).
    assert!(run.commands.iter().all(|c| c
        .after
        .unknown
        .as_ref()
        .is_none_or(|g| rule_e_gap(&format!("{:?}", g.cause)))));
}

/// The summary of the declaring module made from source has the aliases of descriptions with
/// their targets' types (the types real Lean prints for them, `lean/u_use.txt`), the private
/// one under its private name, and no constant for the alias of a `Nat`.
#[test]
fn alias_constants_have_the_targets_types() {
    let (summaries, _, _) = runs(&|s| Frontend::new(layered(s)));
    let decl = summaries.last().expect("the declaring module's summary");
    let ty_of = |n: &str| {
        decl.consts
            .iter()
            .find(|c| c.name.to_string() == n)
            .map(|c| c.ty.to_string())
    };
    // `#check` of real Lean in `u_use.lean`: `AliasT.inQ : Lean.ParserDescr`, …
    let lean = read(&dir().join("lean/u_use.txt"));
    for line in lean.lines() {
        let Some((name, ty)) = line.split_once(" : ") else {
            continue;
        };
        if ty.starts_with("Lean.") {
            assert_eq!(ty_of(name).as_deref(), Some(ty), "{name}");
        } else {
            assert_eq!(ty_of(name), None, "{name} is no parser constant");
        }
    }
    assert_eq!(ty_of("AliasT.inD").as_deref(), Some("Lean.ParserDescr"));
    assert_eq!(
        ty_of("_private.AliasT.Decl.0.AliasT.inPriv").as_deref(),
        Some("Lean.ParserDescr")
    );
    let refs: Vec<String> = decl
        .defs
        .iter()
        .filter(|d| d.name.to_string() == "AliasT.trQ")
        .filter_map(|d| d.tree.as_ref())
        .map(|t| serde_json::to_string(t).expect("JSON"))
        .collect();
    assert_eq!(refs, vec![r#"{"c":"ref","decl":"AliasT.tr"}"#.to_owned()]);
}

/// An alias whose target is unknown is Lean's error (`lean/u_ns.txt`: "Unknown constant
/// `noSuchParser`"), with nothing declared.
#[test]
fn an_unknown_target_is_leans_error() {
    let (_, importers, _) = runs(&|s| Frontend::new(layered(s)));
    let lean = read(&dir().join("lean/u_ns.txt"));
    let expected = "Unknown constant `noSuchParser`";
    assert!(lean.contains(expected), "{lean}");
    let (_, run) = importers
        .iter()
        .find(|(id, _)| id == "u_ns")
        .expect("u_ns ran");
    let found = run
        .commands
        .iter()
        .flat_map(|c| c.effect_messages.iter())
        .any(|m| m.data.contains(expected));
    assert!(found, "no message with {expected}");
}

/// The differences of [`GEN_IMPORTERS`] from their expectation and from real Lean's trees (up
/// to the expected gap, inclusive), under the frontends `frontend_of` makes (the opt-in on).
fn gen_differences(frontend_of: &dyn Fn(Vec<ModuleSummary>) -> Frontend) -> Vec<Difference> {
    // The declaring modules under the opt-in as well: their summaries are partial behind rule
    // E's gap otherwise.
    let assumed = |s| frontend_of(s).assume_user_code(true);
    let (summaries, _, _) = runs(&assumed);
    let frontend = assumed(summaries);
    let mut out = Vec::new();
    for &(id, expected, refusal) in GEN_IMPORTERS {
        let text = read(&dir().join("use").join(format!("{id}.lean")));
        let mut config = FileConfig::plain(&format!("{id}.lean"));
        config.main_module = Name::mk_simple(id);
        let run = frontend.parse_file(&text, &config);
        let gap = run
            .commands
            .last()
            .map_or(&run.header.after, |c| &c.after)
            .unknown
            .clone();
        let index_of = |prefix: &str| {
            run.commands.iter().position(|c| {
                c.range.is_some_and(|(start, _)| {
                    text.get(run.clamped_byte_offset(start)..)
                        .is_some_and(|t| t.starts_with(prefix))
                })
            })
        };
        if let Some((prefix, message)) = refusal {
            let found = index_of(prefix)
                .is_some_and(|i| messages_of(&run, i).iter().any(|m| m.contains(message)));
            if !found {
                out.push((
                    id.to_owned(),
                    format!("expected Lean's refusal {message:?} at {prefix:?}"),
                ));
            }
        }
        let upto = match expected {
            None => {
                if let Some(g) = gap
                    .as_ref()
                    .filter(|g| !format!("{:?}", g.cause).starts_with("UserCodeAssumed"))
                {
                    out.push((id.to_owned(), format!("expected no gap, ours {g:?}")));
                }
                None
            }
            Some((prefix, words)) => {
                let at = index_of(prefix);
                let ok = gap.as_ref().is_some_and(|g| {
                    let cause = format!("{:?}", g.cause);
                    at.is_some() && g.command_index == at && words.iter().all(|w| cause.contains(w))
                });
                if !ok {
                    out.push((
                        id.to_owned(),
                        format!(
                            "expected the gap at {prefix:?} ({at:?}) with {words:?}, ours {gap:?}"
                        ),
                    ));
                }
                at
            }
        };
        let gold: Vec<serde_json::Value> = read(&dir().join("gold").join(format!("{id}.jsonl")))
            .lines()
            .map(|l| serde_json::from_str(l).expect("a gold record"))
            .collect();
        let commands = gold.get(1..).unwrap_or_default();
        let ran: Vec<_> = run
            .commands
            .iter()
            .filter(|c| !c.output.syntax.is_of_kind(oxilean_syntax::api::eoi_kind()))
            .collect();
        if upto.is_none() && commands.len() != ran.len() {
            out.push((
                id.to_owned(),
                format!("commands: lean {}, ours {}", commands.len(), ran.len()),
            ));
        }
        for (i, (c, step)) in commands.iter().zip(ran.iter()).enumerate() {
            if upto.is_some_and(|u| i > u) {
                break;
            }
            let tree = c["tree"].as_str().unwrap_or_default();
            let printed = print(&step.output.syntax);
            if printed != tree {
                out.push((
                    id.to_owned(),
                    format!("c{i}: tree\nours {printed}\nlean {tree}"),
                ));
            }
        }
    }
    out
}

/// **Step S4v, fourth run: the name of an alias** ([`GEN_IMPORTERS`]): Lean's refusal or the
/// named gap at every alias real Lean refuses, the free controls registered (their
/// `#`-commands parse as in Lean), every tree Lean's up to the gap.
#[test]
fn alias_names_follow_check_not_already_declared() {
    let d = gen_differences(&|s| Frontend::new(layered(s)));
    assert!(d.is_empty(), "{d:#?}");
    // Real Lean's refusals of the two inputs whose other form is a constant of the file.
    for (id, text) in [
        (
            "u_gen_priv",
            "a private declaration `pv` has already been declared",
        ),
        (
            "u_gen_privrev",
            "a non-private declaration `pb` has already been declared",
        ),
    ] {
        let lean = read(&dir().join("lean").join(format!("{id}.txt")));
        assert!(lean.contains(text), "{id}: {lean}");
    }
}

/// A `macro` whose template holds an `alias`: the file of `use/`, its lines (the import is put
/// before them), and what is expected of the port: Lean's parse errors at the places in the part,
/// or a gap at the command with these words.
type TemplateRow = (
    &'static str,
    (usize, usize),
    Result<&'static [&'static str], Gap>,
);
type Gap = (&'static str, &'static [&'static str]);

/// **The target of an `alias` in a macro's template** (step S4w, part B): Lean records the
/// constants it denotes where the macro is defined (`quoteSyntax`), and `alias` takes them
/// (`realizeAliasTarget` through `preprocessSyntaxAndResolve`).
const TEMPLATE_ALIASES: &[TemplateRow] = &[
    // S4w-76: another constant of the name at the use.
    ("u_template_target", (2, 21), Ok(&["12:20", "21:20"])),
    // S4w-82: the template hands its identifier to another macro, which writes the `alias`.
    (
        "u_template",
        (2, 12),
        Err(("zzmo zzal", &["MacroNotExpanded(`N.«commandZzma_:=_»)"])),
    ),
    // S4w-83: Lean finds the instance of a `deriving` first.
    (
        "u_template",
        (13, 22),
        Err(("zzmg zzag", &["MacroNotExpanded(`K.A.commandZzmg_)"])),
    ),
    // S4w-84: the constant of the macro itself.
    ("u_template", (23, 30), Ok(&["8:20"])),
];

#[test]
fn the_target_of_a_template_follows_lean() {
    let assumed = |s| Frontend::new(layered(s)).assume_user_code(true);
    let (summaries, _, _) = runs(&assumed);
    let frontend = assumed(summaries);
    let mut wrong = Vec::new();
    for &(id, (first, last), expected) in TEMPLATE_ALIASES {
        let whole = read(&dir().join("use").join(format!("{id}.lean")));
        let lines: Vec<&str> = whole.lines().collect();
        let text = format!("{}\n{}\n", lines[0], lines[first - 1..last].join("\n"));
        // Lean's parse errors in these lines, at their places in the part.
        let lean: Vec<String> = read(&dir().join("lean").join(format!("{id}.txt")))
            .lines()
            .filter(|l| l.contains(": error: unexpected "))
            .filter_map(|l| {
                let mut at = l.split(':').skip(1);
                let line: usize = at.next()?.parse().ok()?;
                let here = (first..=last).contains(&line);
                here.then(|| format!("{}:{}", line - first + 2, at.next().unwrap_or_default()))
            })
            .collect();
        let run = frontend.parse_file(&text, &FileConfig::plain(&format!("{id}.lean")));
        let ours: Vec<String> = run
            .commands
            .iter()
            .flat_map(|c| &c.output.messages)
            .map(|m| format!("{}:{}", m.position.line, m.position.column))
            .collect();
        let gap = run.commands.last().and_then(|c| c.after.unknown.clone());
        let cause = gap.as_ref().map(|g| format!("{:?}", g.cause));
        let cause = cause.unwrap_or_default();
        let as_expected = match expected {
            Ok(places) => {
                (cause.is_empty() || cause.starts_with("UserCodeAssumed"))
                    && ours == lean
                    && lean == places
            }
            Err((command, words)) => {
                let at = run.commands.iter().position(|c| {
                    c.range.is_some_and(|(start, _)| {
                        text.get(run.clamped_byte_offset(start)..)
                            .is_some_and(|t| t.starts_with(command))
                    })
                });
                at.is_some()
                    && gap.as_ref().is_some_and(|g| g.command_index == at)
                    && words.iter().all(|w| cause.contains(w))
            }
        };
        if !as_expected {
            wrong.push(format!(
                "{id} {first}-{last}: ours {ours:?}, lean {lean:?}, gap {gap:?}"
            ));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The planted fault `AliasNameUnchecked` (the alias's name entered after the bare `contains`
/// test, as before the repair): every input of [`GEN_IMPORTERS`] differs (the alias Lean
/// refuses is entered in a state counted as assumed, and the `syntax` naming it registers).
#[cfg(feature = "instrument-faults")]
#[test]
fn planted_alias_name_unchecked_is_caught() {
    use oxilean_syntax::frontend::FrontendFault;
    let d = gen_differences(&|s| {
        Frontend::new(layered(s)).with_fault(FrontendFault::AliasNameUnchecked)
    });
    eprintln!("AliasNameUnchecked: {d:#?}");
    let caught: std::collections::BTreeSet<&str> = d.iter().map(|(id, _)| id.as_str()).collect();
    for (id, _, _) in GEN_IMPORTERS {
        assert!(caught.contains(id), "{id} not caught: {d:#?}");
    }
}

/// The planted fault `AliasOfDescrDropped` (the alias declares nothing the parser reads): the
/// `syntax` commands naming an alias differ from real Lean.
#[cfg(feature = "instrument-faults")]
#[test]
fn planted_alias_of_descr_dropped_is_caught() {
    use oxilean_syntax::frontend::FrontendFault;
    let (_, _, d) =
        runs(&|s| Frontend::new(layered(s)).with_fault(FrontendFault::AliasOfDescrDropped));
    eprintln!("AliasOfDescrDropped: {d:#?}");
    assert!(!d.is_empty());
}

/// The regeneration: real Lean builds the three modules (`lean -o`, below
/// `std::env::temp_dir()`) and answers every file with the recorded output.
#[test]
fn alias_fixtures_regenerate() {
    let Some(lean) = std::env::var_os(common::ENV_LEAN_BIN).filter(|l| !l.is_empty()) else {
        eprintln!("skipped: {} is not set", common::ENV_LEAN_BIN);
        return;
    };
    let goldparse = std::env::var_os("OXILEAN_GOLDPARSE_BIN").filter(|b| !b.is_empty());
    let build = std::env::temp_dir().join(format!("oxilean-w11-balias-{}", std::process::id()));
    let lean_path = match std::env::var("LEAN_PATH") {
        Ok(path) if !path.is_empty() => format!("{path}:{}", build.display()),
        _ => build.display().to_string(),
    };
    let strip = |text: &str| -> Vec<serde_json::Value> {
        text.lines()
            .map(|l| {
                let mut v: serde_json::Value = serde_json::from_str(l).expect("JSON");
                if let Some(s) = v.get_mut("stats").and_then(|s| s.as_object_mut()) {
                    s.remove("seconds");
                }
                v
            })
            .collect()
    };
    let run_goldparse = |src: &Path, file: &str, recorded: &Path, fresh: &Path| {
        let Some(goldparse) = &goldparse else {
            return;
        };
        let status = std::process::Command::new(goldparse)
            .args(["--src", "."])
            .arg("--out")
            .arg(build.join("gold"))
            .args([
                "--mode",
                "full",
                "--no-elide-body",
                "--no-elide-by",
                "--no-mathlib-options",
                "--force",
            ])
            .arg(file)
            .env("LEAN_PATH", &lean_path)
            .current_dir(src)
            .status()
            .expect("the goldparse binary can be started");
        assert!(status.success(), "{file}: goldparse failed");
        assert!(
            strip(&read(fresh)) == strip(&read(recorded)),
            "{file}: goldparse's answer changed"
        );
    };
    for (path, _) in MODULES {
        let olean = build.join(format!("{path}.olean"));
        if let Some(parent) = olean.parent() {
            std::fs::create_dir_all(parent).expect("the build directory");
        }
        let status = std::process::Command::new(&lean)
            .arg("-o")
            .arg(&olean)
            .arg("-i")
            .arg(build.join(format!("{path}.ilean")))
            .arg(format!("{path}.lean"))
            .env("LEAN_PATH", &lean_path)
            .current_dir(dir().join("src"))
            .status()
            .expect("the Lean binary can be started");
        assert!(status.success(), "{path}: lean -o failed");
        run_goldparse(
            &dir().join("src"),
            &format!("{path}.lean"),
            &dir().join("gold-src").join(format!("{path}.jsonl")),
            &build.join("gold").join(format!("{path}.jsonl")),
        );
    }
    let gen_ids: Vec<&str> = GEN_IMPORTERS.iter().map(|(id, _, _)| *id).collect();
    for id in IMPORTERS
        .iter()
        .chain(GAP_IMPORTERS)
        .chain(META_IMPORTERS)
        .chain(gen_ids.iter())
        .chain(&["u_template", "u_template_target"])
    {
        let output = std::process::Command::new(&lean)
            .arg(format!("{id}.lean"))
            .env("LEAN_PATH", &lean_path)
            .current_dir(dir().join("use"))
            .output()
            .expect("the Lean binary can be started");
        let text = String::from_utf8_lossy(&output.stdout).into_owned();
        let recorded = read(&dir().join("lean").join(format!("{id}.txt")));
        let recorded = recorded
            .lines()
            .filter(|l| !l.starts_with("rc="))
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(
            text.trim_end(),
            recorded.trim_end(),
            "{id}: lean's answer changed"
        );
        if id.starts_with("u_template") {
            continue;
        }
        run_goldparse(
            &dir().join("use"),
            &format!("{id}.lean"),
            &dir().join("gold").join(format!("{id}.jsonl")),
            &build.join("gold").join(format!("{id}.jsonl")),
        );
    }
    let _ = std::fs::remove_dir_all(&build);
}
