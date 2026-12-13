//! **Command kinds of imported modules and the macros and elaborators the imports add** (wave
//! W11, step S4c, entry 1; findings A-F1 and B2 of the S4b review), checked against real Lean.
//!
//! `elabCommand` (`Lean/Elab/Command.lean`, about lines 774-860) expands a command with the
//! macros of its kind, newest first, then runs its elaborators, and logs "elaboration function
//! for `k` has not been implemented" when there is none; the macros and elaborators of an
//! imported module are the exported (global and scoped, never local) entries of
//! `macroAttribute` and `commandElabAttribute` (`Lean/KeyedDeclsAttribute.lean`). The driver
//! reads the toolchain's from `data/core.cmdkinds.jsonl` and an imported module's from its
//! summary (`ModuleSummary::command_rules`); a macro of an import that the port does not expand
//! is `MacroNotExpanded`, an elaborator of an import `ElabCommandEffectUnknown`.
//!
//! The fixtures (`tests/fixtures/frontend/imported_rules/`): `src/ImpR/Mac.lean` declares the
//! command macro `mk_zzz` (its expansion declares the notation `zzz`: probe `W11RA` of the
//! review), the command `mk_e` with an `elab_rules`, `mk_none` without any rule, `mk_loc` with a
//! `local macro_rules` and `mk_sc` with a `scoped macro_rules` in the namespace `ImpR`;
//! `src/ImpR/Foreign.lean` adds a `macro_rules` for the toolchain's `#print`;
//! `src/ImpR/AttrMac.lean` gives the command `mk_attr` a macro by `@[macro mkAttr] def …` (the
//! shape of Mathlib's `lemma`, its body a quotation: outside the closed set of
//! `command::macro_code`); `src/ImpR/Code.lean` gives commands macros written as Lean code
//! (`my_lemma`: Mathlib's `expandLemma` with its kinds renamed; `my_ns`: `modifyArg 0x0`;
//! `my_end`: `modifyArg 7` out of range, a tree that `end`'s elaborator does not match; outside
//! the set: `my_throw` with `Macro.throwUnsupported`, `my_do` with a `do` block). Fourteen
//! importers use them; `use/u_rebound.lean` and `use/u_rebound_ns.lean` register kinds named as
//! Batteries' `alias` and Mathlib's `scoped[NS]` themselves (the hand ports apply only to the
//! declaring module's kind, finding A-F5; generator `irules/gen-one.sh`). `src/ImpR/Scope.lean`
//! (step S4d, entry 1) gives templates that declare `syntax (name := k) …`, used by
//! `u_scope_nested`, `u_scope_in` (`open X in`, `set_option … in`) and `u_scope_init`
//! (`initialize` and `syntax` in one expansion): real Lean's kinds `_hyg.5`, `_hyg.11`, `_hyg.9`,
//! `_hyg.3` (generator `handover/w11-s4d-work/irules/gen-irules-scope.sh`). `src/ImpR/NoNl.lean`
//! (step S4d, entry 5) ends with a macro use and no final newline: the quotation context of its
//! expansion hashes the command's text (Lean's `_hygCtx` number 1529266060, read by `u_eof`;
//! generator `irules/gen-eof.sh`). `src/ImpR/Fun.lean` (step S4e, entry 1 (b)) gives commands
//! macros written as `fun` with quotation-pattern alternatives (`fnA`: `$x:num`, `$x:ident`
//! and `Macro.throwUnsupported`; `fnS`: a recursion that re-inserts `$y $ys*`; `fnD`: a `do`
//! block with a `let` and `$[with $n?]?`; `fnO`), used by `u_fun_a`, `u_fun_s`, `u_fun_d`
//! (each arm declares another notation; `fn_a "s"` falls through to Lean's "has not been
//! implemented") and in the defining file itself by `u_fun_self` (generator
//! `handover/w11-s4e-work/fun1/gen-fun1.sh`); `src/ImpR/FunAttr.lean` gives such definitions
//! without an attribute and makes one a macro by `attribute [macro faK] expandFa` (used by
//! `u_fun_attr`), and `u_fun_local` adds the entries of its own definitions by `attribute
//! [local macro k] f` in a section and `attribute [macro k] Lc.f` (generator `gen-fun2.sh`);
//! `u_fun_foreign` adds own macro entries for toolchain kinds (`#print`, `namespace`): an
//! erased one, two local ones in a section tried newest first (generator
//! `handover/w11-s4e-work/fun3/gen-fun3.sh`); `src/ImpR/OpenRule.lean` adds a `macro_rules`
//! for the toolchain's `open`, which Lean tries for the `open` nested in `u_open_in`'s
//! `open Foo in …` (step S4f, finding B3; generator `handover/w11-s4f-work/irules/gen-open.sh`).
//! `src/ImpR/Opt.lean` and `OptDep.lean` (step S4g, entry 2) use the toolchain's
//! `register_option` (its hand port, `frontend::toolchain_macros`): the declared option name takes
//! the kind name `syntax "zzopt"` would get (`impROpt.commandZzopt_1` in real Lean); `u_opt` is
//! known (`Lean.Option.register` with pure arguments is of the closed set of initializers),
//! `u_opt_dep` is the header gap (the deprecated option's value names a constant outside the
//! toolchain) and `u_opt_err` is `register_option`'s error (Lean declares nothing; the port names
//! the gap `MacroNotExpanded`). `src/ImpR/LinterSet.lean` uses the toolchain's elaborator
//! `register_linter_set` with and without a doc comment (its hand port too: the set's name is
//! declared, `impRLs.commandZzls_1` and `impRLs.commandZzlsd_1` in real Lean); `u_linter_set` is
//! known (`Lean.Linter.registerSet` is of the closed set) and uses the option the set declares
//! (generator `handover/w11-s4g-work/irules/gen-ls.sh`).
//! `use/u_seal.lean` (step S4g, entry 2) uses the toolchain's `seal` and `unseal`, which the port
//! does not expand (their quotation names the attribute by an identifier of its own text inside
//! `attribute`): the named gap at `seal` (generator `handover/w11-s4g-work/irules/gen-seal.sh`).
//! `src/ImpR/InitLet.lean` (step S4g, entry 3) binds a pure fold with `let` before
//! `registerSimplePersistentEnvExtension`, the form of `Batteries.Linter.Basic`'s first
//! initializer: real Lean's probe shows nothing added, and the importer `u_init_let` was known until step S4h
//! (generator `handover/w11-s4g-work/irules/gen-let.sh`).
//! `src/ImpR/InitAlias.lean` (an `initialize` calling `Parser.registerAlias`), `InitTrace.lean`
//! (initializers of the closed set) and `InitQuiet.lean` (step S4g: an `initialize` outside the
//! closed set that adds nothing the parser reads) have real Lean's probe records
//! (`tests/fixtures/frontend/init_probe/`, made by `InitProbe.lean` there; module
//! `mode_n/init_answers.rs` derives which modules a record answers). Until step S4m an answer
//! made `u_init_quiet` known; since S4m no answer lifts anything (the importer is the gap of
//! its import's initializer), and the records are evidence only (generator
//! `handover/w11-s4g-work/irules/gen-quiet.sh`). `src/ImpR/TaskInit.lean` with
//! `use/u_task_init.lean` (step S4m, finding F1 of the final check of S4l): an `initialize` that
//! starts a task which registers a linter after the initializer returned; the probe records
//! nothing written, real Lean runs the linter after every command of the importer, which is
//! the gap `UserCodeInForce` of the initializer (generator `handover/w11-s4m-work/gen.sh`).
//! `src/ImpR/InitLinter.lean` (step S4h) adds a linter in an `initialize` (probe record: one
//! linter more, nothing else): `u_init_linter` is the gap with and without the measured
//! answers. The user-code decision's fixtures (step S4h, copied from
//! `handover/w11-usercode-design/attack-a` and `attack-b`): `src/AB/M.lean` (an extension whose
//! `addImportedFn` calls an `implemented_by` function writing the alias table) with
//! `use/use_simple.lean`; `src/Atk/A2.lean` (an attribute whose `erase` adds a token) with
//! `use/r8_erase.lean`; `src/Atk/A.lean` (a scoped extension whose `addEntry` writes the alias
//! table at `open`, a hand-written `ParserDescr` and a `term_elab` computed by code) and
//! `src/Atk/B.lean` with `use/c_use.lean`: every importer is the gap `UserCodeInForce` of the
//! first function stored (generator `handover/w11-s4h-work/irules/gen-uc.sh`).
//! Real Lean built the
//! modules with `lean -o` and answered every file
//! with `goldparse` of `gold-tools-v2` (`stats.seconds` removed) and with `lean`
//! (`lean/<id>.txt`); the generator is `handover/w11-s4c-work/irules/gen-irules-3.sh` of the
//! corpus directory, and
//! [`imported_rules_fixtures_regenerate`] runs the same commands when `OXILEAN_LEAN_BIN` is set
//! (and `goldparse` when `OXILEAN_GOLDPARSE_BIN` is set, with the toolchain's `lib/lean` in the
//! caller's `LEAN_PATH`).

#[path = "common/mod.rs"]
mod common;
#[path = "mode_n/init_answers.rs"]
mod init_answers;

use oxilean_syntax::canon::print;
use oxilean_syntax::command::macro_code::MacroCode;
use oxilean_syntax::frontend::layered::{Layered, ModuleSource};
use oxilean_syntax::frontend::summary::{
    CodeRunTime, ModuleSummary, SummaryCommandRule, SummaryScope, SummaryStatus, UserCodeEntry,
};
use oxilean_syntax::frontend::toolchain::Toolchain;
use oxilean_syntax::frontend::{
    CommandStatus, FileConfig, FileOutput, Frontend, StateGap, StateGapCause,
};
use oxilean_syntax::name::Name;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/frontend/imported_rules")
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The declaring modules in import order (path below `src/` without `.lean`, module name).
const MODULES: &[(&str, &str)] = &[
    ("ImpR/Mac", "ImpR.Mac"),
    ("ImpR/Foreign", "ImpR.Foreign"),
    ("ImpR/AttrMac", "ImpR.AttrMac"),
    ("ImpR/Code", "ImpR.Code"),
    ("ImpR/Tmpl", "ImpR.Tmpl"),
    ("ImpR/Tmpl2", "ImpR.Tmpl2"),
    ("ImpR/Scope", "ImpR.Scope"),
    ("ImpR/NoNl", "ImpR.NoNl"),
    ("ImpR/Fun", "ImpR.Fun"),
    ("ImpR/FunAttr", "ImpR.FunAttr"),
    ("ImpR/OpenRule", "ImpR.OpenRule"),
    ("ImpR/ScopedTok", "ImpR.ScopedTok"),
    ("Batteries/Tactic/Alias", "Batteries.Tactic.Alias"),
    ("ImpR/AliasRule", "ImpR.AliasRule"),
    ("ImpR/InitAlias", "ImpR.InitAlias"),
    ("ImpR/InitTrace", "ImpR.InitTrace"),
    ("ImpR/InitQuiet", "ImpR.InitQuiet"),
    ("ImpR/Opt", "ImpR.Opt"),
    ("ImpR/OptDep", "ImpR.OptDep"),
    ("ImpR/LinterSet", "ImpR.LinterSet"),
    ("ImpR/InitLet", "ImpR.InitLet"),
    ("ImpR/InitLinter", "ImpR.InitLinter"),
    ("ImpR/InitPExt", "ImpR.InitPExt"),
    ("ImpR/TaskInit", "ImpR.TaskInit"),
    ("AB/M", "AB.M"),
    ("Atk/A", "Atk.A"),
    ("Atk/A2", "Atk.A2"),
    ("Atk/B", "Atk.B"),
];

/// The gap of a header behind an initializer of `module` that the port does not follow.
fn initializer_gap(module: &str) -> Option<(usize, StateGapCause)> {
    Some((
        usize::MAX,
        StateGapCause::UserCodeInForce {
            entry: UserCodeEntry::Initializer {
                module: Name::dotted(module),
                why: "an `initialize` runs code other than `register_parser_alias` and the \
                      closed set of registrations"
                    .to_owned(),
            },
        },
    ))
}

/// The gap of a header behind a function `module`'s initializer stores (step S4h).
fn stored_gap(
    module: &str,
    registration: &str,
    field: &str,
    runs: &[CodeRunTime],
) -> Option<(usize, StateGapCause)> {
    Some((
        usize::MAX,
        StateGapCause::UserCodeInForce {
            entry: UserCodeEntry::StoredFunction {
                module: Name::dotted(module),
                registration: Name::dotted(registration),
                field: Name::mk_simple(field),
                runs: runs.to_vec(),
            },
        },
    ))
}

/// The summaries with rule E's entries of step S4i removed (attributes, rules, deriving
/// clauses, declaration forms) and their partial status cleared: the tests that take one rule
/// apart (unrecorded rules, a wrong measured answer for an initializer) see that rule alone,
/// as [`unrecorded_rules_are_a_gap`] removes the recorded rules. The initializer entries of
/// step S4h stay.
fn without_rule_e(summaries: &mut [ModuleSummary]) {
    for s in summaries {
        if let Some(code) = s.user_code.as_mut() {
            code.retain(|c| c.entry.is_initializer_entry());
        }
        let rule_e = format!("{:?}", s.status);
        if rule_e.contains("UserCodeInForce") || rule_e.contains("UserCodeRunAt") {
            s.status = Default::default();
        }
    }
}

/// **Rule E (step S4i)**: the first gap of a file whose own commands or import closure hold user
/// code in force or a door, before the gap the fixture was written for ([`expected_gap`], which
/// still bounds the trees compared with Lean's and the messages). The causes, each from the
/// door table (`data/doors.tsv`) or D3.2:
/// - `ImpR.Mac`'s `elab_rules` (c3): a declaring command of an elaborator (case 3), in force in
///   every importer;
/// - `ImpR.Code`'s `@[macro myThrow] def expandMyThrow := fun _ => Macro.throwUnsupported` (c12)
///   and `ImpR.AttrMac`'s `@[macro mkAttr] def expandMkAttr := fun _ => `(…)` (c2): `macro` is
///   an `R` row and the bodies are outside `command::macro_code`'s set (the port names them
///   `MacroNotExpanded` at their use), so they are Lean code (until S4i their uses were the
///   gaps);
/// - (until step S4k: `ImpR.Fun`, `ImpR.FunAttr` (c3), `u_fun_self`, `u_fun_local` (c2) and the
///   importers of the first two, because `(command| …)` patterns are `dynamicQuot` nodes, then
///   an unconditional `kind … C` row. Since door round six the row carries the condition
///   `quot-parser-decl` (`audit-cost/REPORT.md` (d)): a category quotation evaluates no user
///   code, so these files follow their fixtures' own gaps again);
/// - `ImpR.InitAlias`'s `@[combinator_parenthesizer]` (c2, before its `initialize`): an `R` row;
/// - `Atk.A`'s `@[term_elab atkK] def atkElab` (line 24, before the scoped extension of its
///   `initialize`): an `R` row, the first entry by position in the importers `c_use`, `Atk.B`.
fn rule_e_gap(id: &str) -> Option<(usize, StateGapCause)> {
    let in_force = |entry: UserCodeEntry| StateGapCause::UserCodeInForce { entry };
    let elab_rules = || UserCodeEntry::Rule {
        kind: Name::dotted("Lean.Parser.Command.elab_rules"),
        why: "elaborator".to_owned(),
        module: Name::dotted("ImpR.Mac"),
    };
    let attr = |a: &str, decl: &str, module: &str| UserCodeEntry::Attribute {
        attr: Name::mk_simple(a),
        decl: Name::dotted(decl),
        module: Name::dotted(module),
    };
    let header = usize::MAX;
    match id {
        "ImpR.Mac" => Some((3, in_force(elab_rules()))),
        "u_elab" | "u_local" | "u_mac" | "u_none" | "u_rebound" | "u_rebound_ns" | "u_scoped"
        | "u_toolchain" => Some((header, in_force(elab_rules()))),
        "ImpR.AttrMac" => Some((2, in_force(attr("macro", "expandMkAttr", "ImpR.AttrMac")))),
        "u_attr" => Some((
            header,
            in_force(attr("macro", "expandMkAttr", "ImpR.AttrMac")),
        )),
        "ImpR.Code" => Some((12, in_force(attr("macro", "expandMyThrow", "ImpR.Code")))),
        "u_code_do" | "u_code_lemma" | "u_code_ns" | "u_code_outside" => Some((
            header,
            in_force(attr("macro", "expandMyThrow", "ImpR.Code")),
        )),
        "ImpR.InitAlias" => Some((
            2,
            in_force(attr(
                "combinator_parenthesizer",
                "parenthesizer",
                "ImpR.InitAlias",
            )),
        )),
        "u_init_alias" => Some((
            header,
            in_force(attr(
                "combinator_parenthesizer",
                "parenthesizer",
                "ImpR.InitAlias",
            )),
        )),
        "c_use" | "Atk.B" => Some((header, in_force(attr("term_elab", "atkElab", "Atk.A")))),
        _ => None,
    }
}

/// Under the opt-in Assumed ([`runs_assumed`], step S4j): the first REAL gap of a file. The
/// user-code causes of [`expected_gap`] (step S4h's imported initializers and stored functions)
/// are passed over like rule E's; the trees stay compared only up to them (the code ran in
/// Lean, the port assumed it inert). `Atk.A`'s own run has a real gap behind its user code (a
/// `ParserDescr` term the evaluator does not read, `CommandNotImplemented`): its importers
/// `Atk.B` and `c_use` read that partial summary, which the opt-in brings forward (the first
/// real gap wins).
fn assumed_gap(id: &str) -> Option<(usize, StateGapCause)> {
    let not_read = "CommandNotImplemented(NotImplemented(\"a `ParserDescr` term of kind ident \
                    (only constructor applications with literal arguments are evaluated)\"))";
    let partial = |module: &str| {
        Some((
            usize::MAX,
            StateGapCause::ImportedSummaryPartial {
                module: Name::dotted(module),
                cause: not_read.to_owned(),
            },
        ))
    };
    match id {
        "Atk.B" => partial("Atk.A"),
        "c_use" => partial("Atk.B"),
        _ => expected_gap(id).filter(|(_, c)| {
            !matches!(
                c,
                StateGapCause::UserCodeInForce { .. } | StateGapCause::UserCodeRunAt { .. }
            )
        }),
    }
}

/// The first gap of the plain elaboration context (step S4n, entry 3) where nothing of rule E
/// comes first: both are its wide side (a rule counts whatever its kind and scope; real Lean
/// registers what follows). The driver applies the effect after this gap, so the trees after
/// it are still compared up to [`expected_gap`]; under the opt-in the foreign rule is assumed
/// and the gap is gone.
fn not_plain_gap(id: &str) -> Option<(usize, StateGapCause)> {
    use oxilean_syntax::frontend::plain::PlainCondition;
    let foreign = |index: usize, rule: &str, decision: &'static str| {
        Some((
            index,
            StateGapCause::ContextNotPlain {
                condition: PlainCondition::ForeignRule {
                    rule: rule.to_owned(),
                },
                decision,
            },
        ))
    };
    match id {
        // `attribute [macro Lean.Parser.Command.namespace] nsMac`: the erased `prC` on
        // `#print` still counts (an erased rule counts from its command on).
        "u_fun_foreign" => foreign(7, "a rule of the file on `Lean.Parser.Command.print`", "E3"),
        // `scoped syntax "fooTok"` with `ImpR.OpenRule`'s `macro_rules` for `open` imported.
        "u_open_in" => foreign(
            1,
            "a rule of `ImpR.OpenRule` on `Lean.Parser.Command.open`",
            "E2",
        ),
        _ => None,
    }
}

/// Each importer with the command whose effect the port cannot know (index, cause), if any:
/// up to it every tree is real Lean's, after it every command carries the gap.
fn expected_gap(id: &str) -> Option<(usize, StateGapCause)> {
    let kind = |k: &str| Name::dotted(k);
    match id {
        "u_elab" => Some((
            1,
            StateGapCause::ElabCommandEffectUnknown(kind("commandMk_e")),
        )),
        "u_foreign" => Some((
            1,
            StateGapCause::MacroNotExpanded(kind("Lean.Parser.Command.print")),
        )),
        "u_scoped" => Some((2, StateGapCause::MacroNotExpanded(kind("commandMk_sc")))),
        "u_attr" => Some((0, StateGapCause::MacroNotExpanded(kind("mkAttr")))),
        "u_code_do" => Some((0, StateGapCause::MacroNotExpanded(kind("myDo")))),
        "u_code_outside" => Some((0, StateGapCause::MacroNotExpanded(kind("myThrow")))),
        // The tracker's port of `scoped[NS]` does not apply to a kind of that name the file
        // registered itself (finding A-F5): conservative, Lean gives its "has not been
        // implemented" error.
        // `open Inner` of a template defined in `namespace ImpP`: Lean opens `ImpP.Inner`
        // (preresolved where the macro is defined); the port does not record that.
        "u_tmpl_preres" => Some((
            0,
            StateGapCause::MacroNotExpanded(kind("ImpP.commandMk_open")),
        )),
        // `attribute [-macro] prC in #print "f"`: the erasure is a leaf inside `… in`, applied
        // by the driver after the command, so the nested `#print` is not known (Lean: printed).
        "u_fun_foreign_in" => Some((
            3,
            StateGapCause::ElabCommandEffectUnknown(kind("Lean.Parser.Command.print")),
        )),
        // `attribute [local macro open] opM in open Foo`: the same for an addition and a kind
        // the tracker takes apart (Lean: `open Foo` expanded to a notation).
        "u_fun_foreign_in2" => Some((
            2,
            StateGapCause::ElabCommandEffectUnknown(kind("Lean.Parser.Command.open")),
        )),
        // `open Foo in …`: `ImpR.OpenRule`'s `macro_rules` for `open` is tried for the nested
        // `open Foo` too (Lean: `0 : Nat`, its expansion `#check 0`); the port asks the
        // imports' entries at every node it elaborates and does not run a `macro_rules`
        // (step S4f, finding B3).
        "u_open_in" => Some((
            3,
            StateGapCause::MacroNotExpanded(kind("Lean.Parser.Command.open")),
        )),
        // Step S4o, entry 3 (a): the same rule of an import on the nested `open Foo2`, the
        // scoped parser declared by another import (`ImpR.ScopedTok`), nothing of the file
        // generating syntax, so no plain-context gap comes first (Lean: `0 : Nat`).
        "u_open_in2" => Some((
            0,
            StateGapCause::MacroNotExpanded(kind("Lean.Parser.Command.open")),
        )),
        // `alias Foo := Nat.add` with `ImpR.AliasRule`'s `macro_rules` for the kind its
        // declaring module (the stand-in `Batteries.Tactic.Alias`) registered: Lean runs the
        // newer macro (`namespace Foo`, so `fooTok` is Foo's token), the hand port of
        // Batteries' `alias` does not apply (step S4f, finding B4).
        "u_rebound_rule" => Some((
            3,
            StateGapCause::MacroNotExpanded(kind("Batteries.Tactic.Alias.alias")),
        )),
        // `ImpR.InitAlias`'s `initialize` calls `Parser.registerAlias` itself: Lean runs it
        // when the file imports the module, so `impRiAlias` is in force (Lean: `zzinit 1`
        // parses); the port does not follow such a body: no command is known (step S4f,
        // entry 1 (d)).
        "u_init_alias" => initializer_gap("ImpR.InitAlias"),
        // `ImpR.InitQuiet`'s `initialize` is outside the closed set: the importer is the gap,
        // although real Lean's probe records nothing added (since step S4m no measured answer
        // makes a state known).
        "u_init_quiet" => initializer_gap("ImpR.InitQuiet"),
        // `register_option` with `@[deprecated impRDep.new …]` (step S4g): the initializer's
        // value names a constant outside the toolchain, so it is not of the closed set.
        "u_opt_dep" => initializer_gap("ImpR.OptDep"),
        // Step S4h: `ImpR.InitLet`'s extension stores `addImportedFn` (a `fun`, run at every
        // import) and `addEntryFn` (a `let`-bound `fun`): user code in force, with and without
        // the measured answer (real Lean's probe: nothing added at the import).
        "u_init_let" => stored_gap(
            "ImpR.InitLet",
            "Lean.registerSimplePersistentEnvExtension",
            "addImportedFn",
            &[CodeRunTime::Import],
        ),
        // Step S4l, entry 7 (finding B2-F1): `ImpR.InitPExt`'s `initialize` calls
        // `registerPersistentEnvExtension`, a `reg` row outside the closed set: the initializer
        // is code the port does not follow, and its extension stores functions (real Lean prints
        // from its `addImportedFn` in `u_init_pext`). The initializer's entry comes first;
        // the stored function follows it in the summary
        // ([`planted_reg_row_calls_ignored_is_caught`]).
        "u_init_pext" => initializer_gap("ImpR.InitPExt"),
        // Step S4m, entry 1 (finding F1 of the final check of S4l): `ImpR.TaskInit`'s
        // `initialize` only starts a task, which registers a linter after the initializer
        // returned (real Lean prints `USER LINTER ran` after the commands of `u_task_init`, and
        // its probe records nothing written). The importer is the gap of the initializer, with
        // and without any answer.
        "u_task_init" => initializer_gap("ImpR.TaskInit"),
        // Step S4h: `ImpR.InitLinter`'s initializer adds a linter; the measured answer does not
        // answer a record that shows a linter added.
        "u_init_linter" => initializer_gap("ImpR.InitLinter"),
        // The user-code decision's fixtures (step S4h): `AB.M`'s `addImportedFn` calls an
        // `implemented_by` function writing the alias table (Lean: `str` names `ident` in
        // `use_simple`); `Atk.A2`'s attribute `erase` adds a token (Lean: `tkErase` is a token
        // after `attribute [-atk_er]` in `r8_erase`); `Atk.A`'s scoped `addEntry` writes the
        // alias `name` at `open AtkS` (Lean, `c_use`), and `Atk.B` imports it.
        "use_simple" => stored_gap(
            "AB.M",
            "Lean.registerSimplePersistentEnvExtension",
            "addEntryFn",
            &[CodeRunTime::Apply],
        ),
        "r8_erase" => stored_gap(
            "Atk.A2",
            "Lean.registerBuiltinAttribute",
            "add",
            &[CodeRunTime::Apply],
        ),
        // `Atk.A`'s own run: its `@[term_parser] def atkP : ParserDescr := hijackPD (…)`
        // applies a user function (with `@[implemented_by]`, whose code writes the alias `char`
        // in Lean) that the evaluator of `ParserDescr` terms does not read: the named gap there
        // (step S4h records the answer the tree gives; the hatch itself is entry 2's subject).
        "Atk.A" => Some((
            5,
            StateGapCause::CommandNotImplemented(oxilean_syntax::command::outcome::NotImplemented(
                "a `ParserDescr` term of kind ident (only constructor applications with \
                     literal arguments are evaluated)"
                    .to_owned(),
            )),
        )),
        "c_use" | "Atk.B" => stored_gap(
            "Atk.A",
            "Lean.registerSimpleScopedEnvExtension",
            "addEntry",
            &[
                CodeRunTime::Import,
                CodeRunTime::OpenNamespace,
                CodeRunTime::Apply,
            ],
        ),
        // `register_option`'s error (`deprecation?` set directly): Lean declares nothing; the
        // port does not report the macro's error as Lean's message (step S4g).
        // `seal`'s quotation names the attribute by an identifier of its own text inside
        // `attribute` (`Init/Notation.lean`, lines 1058-1062): not expanded (step S4g).
        "u_seal" => Some((
            3,
            StateGapCause::MacroNotExpanded(kind("Lean.Parser.commandSeal__")),
        )),
        "u_opt_err" => Some((
            0,
            StateGapCause::MacroNotExpanded(kind("Lean.Option.registerOption")),
        )),
        "u_rebound_ns" => Some((
            3,
            StateGapCause::ElabCommandEffectUnknown(kind("Mathlib.Tactic.scopedNS")),
        )),
        _ => None,
    }
}

const IMPORTERS: &[&str] = &[
    "u_attr",
    "u_code_do",
    "u_code_lemma",
    "u_code_ns",
    "u_code_outside",
    "u_elab",
    "u_eof",
    "u_foreign",
    "u_fun_a",
    "u_fun_attr",
    "u_fun_d",
    "u_fun_foreign",
    "u_fun_foreign_in",
    "u_fun_foreign_in2",
    "u_fun_local",
    "u_fun_s",
    "u_fun_self",
    "u_init_alias",
    "u_init_let",
    "u_init_linter",
    "u_init_pext",
    "u_init_quiet",
    "u_init_trace",
    "u_linter_set",
    "u_local",
    "u_mac",
    "u_none",
    "u_open_in",
    "u_open_in2",
    "u_opt",
    "u_opt_dep",
    "u_opt_err",
    "u_rebound",
    "u_rebound_ns",
    "u_rebound_rule",
    "u_scope_in",
    "u_scope_init",
    "u_scope_nested",
    "u_scoped",
    "u_seal",
    "u_task_init",
    "u_tmpl_aesop",
    "u_tmpl_in",
    "u_tmpl_nested",
    "u_tmpl_ns",
    "u_tmpl_open",
    "u_tmpl_out",
    "u_tmpl_preres",
    "u_tmpl_section",
    "u_toolchain",
    "use_simple",
    "r8_erase",
    "c_use",
];

fn layered(summaries: Vec<ModuleSummary>) -> Arc<dyn ModuleSource> {
    let toolchain = Toolchain::shipped().expect("the shipped toolchain builds");
    Arc::new(Layered::new(toolchain, summaries).expect("the summaries layer"))
}

/// One difference between the driver and real Lean.
type Difference = (String, String);

/// The lines `<file>:<line>:<col>: error: <text>` of Lean's answer that are elaboration errors
/// the driver predicts (the "has not been implemented" ones).
fn lean_no_elaborator_errors(id: &str) -> Vec<String> {
    read(&dir().join("lean").join(format!("{id}.txt")))
        .lines()
        .filter(|l| l.contains("has not been implemented"))
        .filter_map(|l| l.split_once(": error: ").map(|(_, t)| t.to_owned()))
        .collect()
}

/// The importers all of whose errors are ones the driver predicts (compared whole).
const FULL_MESSAGES: &[&str] = &["u_code_lemma"];

/// Every error of Lean's answer (the first line of each).
fn lean_errors(id: &str) -> Vec<String> {
    read(&dir().join("lean").join(format!("{id}.txt")))
        .lines()
        .filter_map(|l| l.split_once(": error: ").map(|(_, t)| t.to_owned()))
        .collect()
}

/// Compares one run with its gold file: the trees up to the expected gap, the gap itself, and
/// the effect messages with Lean's "has not been implemented" errors.
fn compare(id: &str, run: &FileOutput, gold: &Path, mode: Mode, out: &mut Vec<Difference>) {
    let assumed = mode == Mode::Assumed;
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
    let header_gap = expected_gap(id).is_some_and(|(i, _)| i == usize::MAX);
    // Under the opt-in Assumed (`runs_assumed`, step S4j): rule E's causes are passed over, so
    // the first real gap is the one the fixture was written for.
    // Isolated (`runs_isolated`): the imported summaries hold no entry of step S4i, so a gap
    // of rule E at the header is gone; a file's own registrations stay in force.
    let rule_e = rule_e_gap(id)
        .filter(|(i, _)| !(mode == Mode::Isolated && *i == usize::MAX))
        .filter(|_| !assumed);
    let first_gap = if assumed {
        assumed_gap(id)
    } else {
        rule_e
            .or_else(|| not_plain_gap(id))
            .or_else(|| expected_gap(id))
    };
    let first_header_gap = first_gap.as_ref().is_some_and(|(i, _)| *i == usize::MAX);
    if real_gap(&run.header.after).is_some() != first_header_gap {
        out.push((
            id.to_owned(),
            format!("header: {:?}", run.header.after.unknown),
        ));
    }
    let expected = expected_gap(id);
    // Under the opt-in: where Lean ran user code (rule E's gap, step S4h's entries) the state
    // is Assumed or a gap, never known (a fault that drops an entry of user code shows here).
    if assumed {
        let is_user_code = |c: &StateGapCause| match c {
            StateGapCause::UserCodeInForce { .. } | StateGapCause::UserCodeRunAt { .. } => true,
            StateGapCause::ImportedSummaryPartial { cause, .. } => cause.starts_with("UserCode"),
            _ => false,
        };
        for (i, c) in [rule_e_gap(id), expected.clone()].into_iter().flatten() {
            if !is_user_code(&c) {
                continue;
            }
            let state = if i == usize::MAX {
                Some(&run.header.after)
            } else {
                run.commands.get(i).map(|s| &s.after)
            };
            if state.is_some_and(|s| s.status() == CommandStatus::Known) {
                out.push((
                    id.to_owned(),
                    format!("c{i}: known where Lean ran user code ({c:?})"),
                ));
            }
        }
    }
    let last_known = expected.as_ref().map_or(usize::MAX, |(i, _)| *i);
    for (i, (c, step)) in commands.iter().zip(ran.iter()).enumerate() {
        // A gap of the header: no command is known.
        if i > last_known || header_gap {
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
    let gap = run
        .commands
        .last()
        .and_then(|c| real_gap(&c.after))
        .map(|g| (g.command_index.unwrap_or(usize::MAX), g.cause.clone()));
    if gap != first_gap {
        out.push((
            id.to_owned(),
            format!("gap: ours {gap:?}, expected {first_gap:?}"),
        ));
    }
    if expected.is_none() {
        let ours: Vec<String> = run
            .commands
            .iter()
            .flat_map(|c| c.effect_messages.iter())
            .map(|m| m.data.clone())
            .filter(|m| m.contains("has not been implemented"))
            .collect();
        let lean = if FULL_MESSAGES.contains(&id) {
            lean_errors(id)
        } else {
            lean_no_elaborator_errors(id)
        };
        let ours: Vec<String> = if FULL_MESSAGES.contains(&id) {
            run.commands
                .iter()
                .flat_map(|c| c.effect_messages.iter())
                .map(|m| m.data.clone())
                .collect()
        } else {
            ours
        };
        if ours != lean {
            out.push((
                id.to_owned(),
                format!("messages: ours {ours:?}, lean {lean:?}"),
            ));
        }
    }
}

/// The runs of the declaring modules (each over the summaries of the ones before it) and of the
/// importers, with every difference from real Lean; `frontend_of` makes the driver.
fn runs(
    frontend_of: &dyn Fn(Vec<ModuleSummary>) -> Frontend,
) -> (Vec<ModuleSummary>, Vec<Difference>) {
    runs_of(frontend_of, Mode::Plain)
}

/// The state's gap when it is a real one (`CommandStatus::Gap`): an Assumed state passed
/// over user code only (step S4j).
fn real_gap(state: &oxilean_syntax::frontend::FrontendState) -> Option<&StateGap> {
    match state.status() {
        CommandStatus::Gap(g) => Some(g),
        _ => None,
    }
}

/// [`runs`] under the opt-in Assumed (`Frontend::assume_user_code(true)`, step S4j): every
/// module and importer passes over rule E's causes (the user code in force and the doors) and
/// computes on, so the mechanisms of the steps before S4i decide the trees again. Their
/// planted faults change what an importer reads from its imports; without the opt-in rule E
/// puts the header of most of those importers behind an earlier gap (an `elab_rules`, an `R`
/// attribute, a `dynamicQuot` door of the imports), which would hide the fault. Under the
/// opt-in each fault stays caught by the files that caught it before step S4i, and
/// [`assumed_runs_follow_lean`] shows that the assumed runs without a fault are real Lean's
/// trees up to the gap each fixture was written for: here the user code in force did leave the
/// parser state alone.
fn runs_assumed(
    frontend_of: &dyn Fn(Vec<ModuleSummary>) -> Frontend,
) -> (Vec<ModuleSummary>, Vec<Difference>) {
    runs_of(&|s| frontend_of(s).assume_user_code(true), Mode::Assumed)
}

/// The base of the fault runs ([`runs_assumed`]): without a fault, every module and importer
/// run under the opt-in Assumed gives real Lean's trees up to its expected gap, with that gap
/// as the first real one.
#[test]
fn assumed_runs_follow_lean() {
    let (summaries, d) = runs_assumed(&|s| Frontend::new(layered(s)));
    assert!(d.is_empty(), "{d:#?}");
    // The modules whose own run met only user code are `Assumed`, made under the opt-in.
    assert!(summaries.iter().all(|s| s.assumed_user_code));
    assert!(summaries
        .iter()
        .any(|s| matches!(s.status, SummaryStatus::Assumed { .. })));
}

/// [`runs`] isolated from rule E (step S4i): every module's summary loses the entries of
/// step S4i ([`without_rule_e`]) before the files after it import it; step S4h's initializer
/// entries stay. Until step S4m the planted fault `AliasesIgnored` of the answer's derivation
/// needed it (a wrong measured answer lifted an initializer entry, which showed only where
/// nothing else of user code was in force); since S4m no answer lifts anything, and the run
/// stays as a check that the initializer entries alone give each fixture's expected gap.
fn runs_isolated(
    frontend_of: &dyn Fn(Vec<ModuleSummary>) -> Frontend,
) -> (Vec<ModuleSummary>, Vec<Difference>) {
    runs_of(frontend_of, Mode::Isolated)
}

/// The base of the isolated run ([`runs_isolated`]): without a fault, every module and
/// importer gives real Lean's trees up to its expected gap, with that gap.
#[test]
fn isolated_runs_follow_lean() {
    let (_, d) = runs_isolated(&|s| Frontend::new(layered(s)));
    assert!(d.is_empty(), "{d:#?}");
}

/// How a fault run reads the fixtures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    /// The shipped driver.
    Plain,
    /// Step S4i's entries removed from the summaries ([`runs_isolated`]).
    Isolated,
    /// The opt-in Assumed ([`runs_assumed`]).
    Assumed,
}

/// [`runs`] in `mode`.
fn runs_of(
    frontend_of: &dyn Fn(Vec<ModuleSummary>) -> Frontend,
    mode: Mode,
) -> (Vec<ModuleSummary>, Vec<Difference>) {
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
            mode,
            &mut out,
        );
        let mut summary = ModuleSummary::of_run(&run);
        if mode == Mode::Isolated {
            without_rule_e(std::slice::from_mut(&mut summary));
        }
        summaries.push(summary);
    }
    let frontend = frontend_of(summaries.clone());
    for id in IMPORTERS {
        let text = read(&dir().join("use").join(format!("{id}.lean")));
        let mut config = FileConfig::plain(&format!("{id}.lean"));
        config.main_module = Name::mk_simple(id);
        let run = frontend.parse_file(&text, &config);
        compare(
            id,
            &run,
            &dir().join("gold").join(format!("{id}.jsonl")),
            mode,
            &mut out,
        );
    }
    (summaries, out)
}

/// **The gate**: every module and importer gives real Lean's trees up to the command whose
/// effect the port cannot know, that command carries the named cause, and a command without
/// any rule gives Lean's message with the state known.
#[test]
fn imported_command_kinds_follow_lean() {
    let (summaries, d) = runs(&|s| Frontend::new(layered(s)));
    // `ImpR.Fun` (step S4e): its four macros, `fun` with quotation alternatives, compiled.
    let fun_rules = summaries
        .iter()
        .find(|s| s.module == Name::dotted("ImpR.Fun"))
        .and_then(|s| s.command_rules.clone())
        .unwrap_or_default();
    let compiled: Vec<bool> = fun_rules
        .iter()
        .map(|r| matches!(r.code, Some(MacroCode::Code { .. })))
        .collect();
    assert_eq!(compiled, vec![true; 4], "{fun_rules:#?}");
    assert!(d.is_empty(), "{d:#?}");
    // What `ImpR.Mac` exports of its rules: the local `macro_rules` is not among them.
    let rule = |kind: &str, elab: bool, scope: SummaryScope| {
        SummaryCommandRule::new(Some(Name::dotted(kind)), elab, scope)
    };
    // The `macro` command's rule carries its template (format 5), the others none.
    let mac_rules = summaries
        .first()
        .and_then(|s| s.command_rules.clone())
        .unwrap_or_default();
    let with_template: Vec<bool> = mac_rules.iter().map(|r| r.template.is_some()).collect();
    assert_eq!(with_template, vec![true, false, false], "{mac_rules:#?}");
    assert_eq!(
        summaries.first().and_then(|s| {
            s.command_rules.clone().map(|rules| {
                rules
                    .into_iter()
                    .map(SummaryCommandRule::without_template)
                    .collect::<Vec<_>>()
            })
        }),
        Some(vec![
            rule("commandMk_zzz", false, SummaryScope::Global),
            rule("commandMk_e", true, SummaryScope::Global),
            rule(
                "commandMk_sc",
                false,
                SummaryScope::Scoped(Name::dotted("ImpR"))
            ),
        ])
    );
    assert_eq!(
        summaries.get(1).and_then(|s| s.command_rules.clone()),
        Some(vec![rule(
            "Lean.Parser.Command.print",
            false,
            SummaryScope::Global
        )])
    );
    // `@[macro mkAttr] def …`: the attribute parser `Lean.Parser.Attr.macro`; its body is a
    // quotation, outside the closed set.
    let attr = summaries.get(2).and_then(|s| s.command_rules.clone());
    assert!(
        matches!(attr.as_deref(), Some([r]) if r.kind == Some(Name::dotted("mkAttr"))
            && matches!(&r.code, Some(MacroCode::Outside { .. }))),
        "{attr:?}"
    );
    // `ImpR.Code`: three macros compiled, two outside the set (with the reason).
    let code = summaries
        .get(3)
        .and_then(|s| s.command_rules.clone())
        .unwrap_or_default();
    let shape: Vec<(String, bool)> = code
        .iter()
        .map(|r| {
            (
                r.kind.as_ref().map(ToString::to_string).unwrap_or_default(),
                matches!(r.code, Some(MacroCode::Code { .. })),
            )
        })
        .collect();
    let expected: Vec<(String, bool)> = [
        ("myLemma", true),
        ("myNs", true),
        ("myEnd", true),
        ("myThrow", false),
        ("myDo", false),
    ]
    .into_iter()
    .map(|(k, c)| (k.to_owned(), c))
    .collect();
    assert_eq!(shape, expected, "{code:#?}");
}

/// The planted fault `PortedKindsUnbound`: the hand ports of Batteries' `alias` and Mathlib's
/// `scoped[NS]` taken for kinds of those names that the file registered itself.
#[cfg(feature = "instrument-faults")]
#[test]
fn planted_ported_kinds_unbound_is_caught() {
    use oxilean_syntax::frontend::FrontendFault;
    let (_, d) =
        runs_assumed(&|s| Frontend::new(layered(s)).with_fault(FrontendFault::PortedKindsUnbound));
    eprintln!("PortedKindsUnbound: {d:#?}");
    let files: std::collections::BTreeSet<&str> = d.iter().map(|(id, _)| id.as_str()).collect();
    let expected: std::collections::BTreeSet<&str> =
        ["u_rebound", "u_rebound_ns"].into_iter().collect();
    assert_eq!(files, expected);
}

/// The planted fault `CodeMacrosNotRun`: the importers whose commands real Lean expands with a
/// macro of the closed set differ.
#[cfg(feature = "instrument-faults")]
#[test]
fn planted_code_macros_not_run_is_caught() {
    use oxilean_syntax::frontend::FrontendFault;
    let (_, d) = runs(&|s| Frontend::new(layered(s)).with_fault(FrontendFault::CodeMacrosNotRun));
    eprintln!("CodeMacrosNotRun: {d:#?}");
    let files: std::collections::BTreeSet<&str> = d.iter().map(|(id, _)| id.as_str()).collect();
    let expected: std::collections::BTreeSet<&str> = [
        "u_code_lemma",
        "u_code_ns",
        "u_fun_a",
        "u_fun_attr",
        "u_fun_d",
        "u_fun_foreign",
        "u_fun_foreign_in",
        "u_fun_local",
        "u_fun_s",
        "u_fun_self",
    ]
    .into_iter()
    .collect();
    assert_eq!(files, expected);
}

/// The planted fault `ForeignMacrosOldestFirst` (step S4e, entry 1 (b)): the file's own macro
/// entries of a kind it did not register tried oldest first. Only `u_fun_foreign` has two such
/// entries that both expand one command (`#print "b"`: real Lean runs the newer `prB`).
#[cfg(feature = "instrument-faults")]
#[test]
fn planted_foreign_macros_oldest_first_is_caught() {
    use oxilean_syntax::frontend::FrontendFault;
    let (_, d) =
        runs(&|s| Frontend::new(layered(s)).with_fault(FrontendFault::ForeignMacrosOldestFirst));
    eprintln!("ForeignMacrosOldestFirst: {d:#?}");
    let files: std::collections::BTreeSet<&str> = d.iter().map(|(id, _)| id.as_str()).collect();
    let expected: std::collections::BTreeSet<&str> = ["u_fun_foreign"].into_iter().collect();
    assert_eq!(files, expected);
}

/// The planted fault `NestedForeignUnchecked` (step S4e, entry 1 (b)): the nested `#print "f"`
/// of `u_fun_foreign_in` is expanded by the entry its `… in` erased, a known row that differs
/// from real Lean.
#[cfg(feature = "instrument-faults")]
#[test]
fn planted_nested_foreign_unchecked_is_caught() {
    use oxilean_syntax::frontend::FrontendFault;
    let (_, d) =
        runs(&|s| Frontend::new(layered(s)).with_fault(FrontendFault::NestedForeignUnchecked));
    eprintln!("NestedForeignUnchecked: {d:#?}");
    let files: std::collections::BTreeSet<&str> = d.iter().map(|(id, _)| id.as_str()).collect();
    let expected: std::collections::BTreeSet<&str> = ["u_fun_foreign_in"].into_iter().collect();
    assert_eq!(files, expected);
}

/// The planted fault `CodeFallThroughIgnored` (step S4e, entry 1 (b)): a macro written as a
/// `fun` with quotation alternatives that declines the command is taken as not expanded, so
/// the importers whose use falls through to Lean's "has not been implemented" differ.
#[cfg(feature = "instrument-faults")]
#[test]
fn planted_code_fall_through_ignored_is_caught() {
    use oxilean_syntax::frontend::FrontendFault;
    let (_, d) =
        runs(&|s| Frontend::new(layered(s)).with_fault(FrontendFault::CodeFallThroughIgnored));
    eprintln!("CodeFallThroughIgnored: {d:#?}");
    let files: std::collections::BTreeSet<&str> = d.iter().map(|(id, _)| id.as_str()).collect();
    let expected: std::collections::BTreeSet<&str> = [
        "u_fun_a",
        "u_fun_attr",
        "u_fun_local",
        "u_fun_s",
        "u_fun_self",
    ]
    .into_iter()
    .collect();
    assert_eq!(files, expected);
}

/// The planted fault `ImportedTemplatesNotRun`: the importers whose commands real Lean expands
/// with an imported `macro` command's template differ (u_mac's `mk_zzz` declares a notation).
#[cfg(feature = "instrument-faults")]
#[test]
fn planted_imported_templates_not_run_is_caught() {
    use oxilean_syntax::frontend::FrontendFault;
    let (_, d) =
        runs(&|s| Frontend::new(layered(s)).with_fault(FrontendFault::ImportedTemplatesNotRun));
    eprintln!("ImportedTemplatesNotRun: {d:#?}");
    let files: std::collections::BTreeSet<&str> = d.iter().map(|(id, _)| id.as_str()).collect();
    let expected: std::collections::BTreeSet<&str> = [
        "u_mac",
        "u_scope_in",
        "u_scope_init",
        "u_scope_nested",
        "u_tmpl_aesop",
        "u_tmpl_in",
        "u_tmpl_nested",
        "u_tmpl_ns",
        "u_tmpl_open",
        "u_tmpl_section",
    ]
    .into_iter()
    .collect();
    assert_eq!(files, expected);
}

/// The planted fault `MacroScopeNestedOffByOne` (step S4d, entry 1): the importers that use an
/// imported template nested or under `… in` get hygienic kinds Lean does not give; a direct use
/// (`u_scope_init`, its `initialize` and `syntax` of one expansion) does not differ.
#[cfg(feature = "instrument-faults")]
#[test]
fn planted_macro_scope_off_by_one_is_caught_on_imports() {
    use oxilean_syntax::frontend::FrontendFault;
    let (_, d) =
        runs(&|s| Frontend::new(layered(s)).with_fault(FrontendFault::MacroScopeNestedOffByOne));
    eprintln!("MacroScopeNestedOffByOne: {d:#?}");
    let files: std::collections::BTreeSet<&str> = d.iter().map(|(id, _)| id.as_str()).collect();
    let expected: std::collections::BTreeSet<&str> =
        ["u_scope_in", "u_scope_nested"].into_iter().collect();
    assert_eq!(files, expected);
}

/// A summary that does not record its rules (`command_rules: None`, as the grammar dump's
/// summaries): no command of a kind the imports may have a rule for is known.
#[test]
fn unrecorded_rules_are_a_gap() {
    let (mut summaries, _) = runs(&|s| Frontend::new(layered(s)));
    for s in &mut summaries {
        s.command_rules = None;
    }
    // Rule E: `ImpR.Mac`'s `elab_rules` would make the header the first gap.
    without_rule_e(&mut summaries);
    let frontend = Frontend::new(layered(summaries));
    let text = read(&dir().join("use").join("u_none.lean"));
    let run = frontend.parse_file(&text, &FileConfig::plain("u_none.lean"));
    let gap = run.commands.last().and_then(|c| c.after.unknown.clone());
    assert_eq!(
        gap.map(|g| (g.command_index, g.cause)),
        Some((
            Some(0),
            StateGapCause::ElabCommandEffectUnknown(Name::dotted("commandMk_none"))
        ))
    );
}

/// The planted fault `ImportedRulesIgnored` (every kind the file did not register taken as a
/// toolchain command without effect, the rule before S4c): every importer with an imported
/// rule or without an elaborator differs from real Lean.
#[cfg(feature = "instrument-faults")]
#[test]
fn planted_imported_rules_ignored_is_caught() {
    use oxilean_syntax::frontend::FrontendFault;
    let (_, d) = runs_assumed(&|s| {
        Frontend::new(layered(s)).with_fault(FrontendFault::ImportedRulesIgnored)
    });
    eprintln!("ImportedRulesIgnored: {d:#?}");
    let files: std::collections::BTreeSet<&str> = d.iter().map(|(id, _)| id.as_str()).collect();
    let expected: std::collections::BTreeSet<&str> = [
        "u_attr",
        "u_code_do",
        "u_code_lemma",
        "u_code_ns",
        "u_code_outside",
        "u_elab",
        "u_foreign",
        "u_fun_a",
        "u_fun_attr",
        "u_fun_d",
        "u_fun_s",
        // Step S4g: as `u_opt` (`zzls`, a kind of `ImpR.LinterSet` without rules).
        "u_linter_set",
        "u_local",
        "u_mac",
        "u_none",
        "u_open_in",
        // Step S4o: the import's rule on the nested `open Foo2` is not asked.
        "u_open_in2",
        // Step S4g: `zzopt`'s "has not been implemented" (a kind of `ImpR.Opt` without rules) is
        // not given, and `register_option`'s error is no longer the named gap.
        "u_opt",
        "u_opt_err",
        "u_rebound_rule",
        "u_scope_in",
        "u_scope_init",
        "u_scope_nested",
        "u_scoped",
        // Step S4g: `seal`'s named gap `MacroNotExpanded` is not given (as `u_opt_err`'s).
        "u_seal",
        "u_tmpl_nested",
        "u_tmpl_ns",
        "u_tmpl_open",
        "u_tmpl_preres",
        "u_tmpl_section",
    ]
    .into_iter()
    .collect();
    assert_eq!(files, expected);
}

/// The regeneration: real Lean builds the modules (`lean -o`, below
/// `std::env::temp_dir()`) and answers every file with the recorded output.
#[test]
fn imported_rules_fixtures_regenerate() {
    let Some(lean) = std::env::var_os(common::ENV_LEAN_BIN).filter(|l| !l.is_empty()) else {
        eprintln!("skipped: {} is not set", common::ENV_LEAN_BIN);
        return;
    };
    let goldparse = std::env::var_os("OXILEAN_GOLDPARSE_BIN").filter(|b| !b.is_empty());
    let build = std::env::temp_dir().join(format!("oxilean-w11-irules-{}", std::process::id()));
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
    // The probe records of the modules with initializers (step S4g): real Lean's run of
    // `InitProbe.lean` over the modules just built.
    let probe_dir =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/frontend/init_probe");
    for module in [
        "ImpR.InitAlias",
        "ImpR.InitTrace",
        "ImpR.InitQuiet",
        "ImpR.InitLet",
        "ImpR.InitLinter",
        "ImpR.InitPExt",
        "ImpR.TaskInit",
    ] {
        let fresh = build.join(format!("{module}.tsv"));
        let status = std::process::Command::new(&lean)
            .arg("--run")
            .arg(probe_dir.join("InitProbe.lean"))
            .arg(module)
            .arg(&fresh)
            // The door tool's registry table (step S4l): the probe classes a written registry
            // `data` by its rows.
            .arg(
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../../tools/lean-grammar-dump/doors/doors.seeds.tsv"),
            )
            .env("LEAN_PATH", &lean_path)
            .status()
            .expect("the Lean binary can be started");
        assert!(status.success(), "{module}: the probe failed");
        assert_eq!(
            read(&fresh),
            read(&probe_dir.join(format!("{module}.tsv"))),
            "{module}: the probe's answer changed"
        );
    }
    for id in IMPORTERS {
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
        run_goldparse(
            &dir().join("use"),
            &format!("{id}.lean"),
            &dir().join("gold").join(format!("{id}.jsonl")),
            &build.join("gold").join(format!("{id}.jsonl")),
        );
    }
    let _ = std::fs::remove_dir_all(&build);
}

/// The planted fault `ImportedRulesAtTopOnly` (step S4f, findings A-F1, B3, B4): the imports'
/// entries are asked for the top-level command only, so the `open Foo` nested in `u_open_in`'s
/// `open Foo in …` is followed by the builtin elaborator (until step S4n in a state counted as
/// known; since then after the plain context's gap), and never
/// for a hand-ported kind its declaring module registered, so `u_rebound_rule`'s `alias` is
/// Batteries' alias.
#[cfg(feature = "instrument-faults")]
#[test]
fn planted_imported_rules_at_top_only_is_caught() {
    use oxilean_syntax::frontend::FrontendFault;
    let (_, d) =
        runs(&|s| Frontend::new(layered(s)).with_fault(FrontendFault::ImportedRulesAtTopOnly));
    eprintln!("ImportedRulesAtTopOnly: {d:#?}");
    let files: std::collections::BTreeSet<&str> = d.iter().map(|(id, _)| id.as_str()).collect();
    // Since step S4n `u_open_in` no longer catches it in this run: its `scoped syntax` is the
    // plain context's gap (entry 3: `ImpR.OpenRule`'s rule on `open`, [`not_plain_gap`]) before
    // the nested `open`. Since step S4o `u_open_in2` catches the nested half again (finding N3
    // of the narrow check of S4n): its scoped parser comes from an import, nothing of the file
    // generates syntax.
    let expected: std::collections::BTreeSet<&str> =
        ["u_open_in2", "u_rebound_rule"].into_iter().collect();
    assert_eq!(files, expected);
}

/// The planted fault `InitializersIgnored` (step S4f, entry 1 (d)): the `[init]` declarations
/// whose code the port does not follow are not recorded, so `u_init_alias` (which imports
/// `ImpR.InitAlias`, whose `initialize` registers `impRiAlias` by calling
/// `Parser.registerAlias`) is taken for known, and its `zzinit 1` is not Lean's tree; and
/// `u_init_quiet` (step S4g), whose import `ImpR.InitQuiet` has an initializer outside the
/// closed set, loses the header gap this run (without a measured answer) expects; and (step
/// S4h) every importer of a module whose initializers store functions.
#[cfg(feature = "instrument-faults")]
#[test]
fn planted_initializers_ignored_is_caught() {
    use oxilean_syntax::frontend::FrontendFault;
    let (_, d) =
        runs_assumed(&|s| Frontend::new(layered(s)).with_fault(FrontendFault::InitializersIgnored));
    eprintln!("InitializersIgnored: {d:#?}");
    let files: std::collections::BTreeSet<&str> = d.iter().map(|(id, _)| id.as_str()).collect();
    // Step S4h: the fault drops every entry of user code, the stored functions too, so the
    // importers of the modules whose initializers store functions lose their header gap as well.
    // Under the opt-in (step S4j) that shows as a header known where Lean ran the code;
    // `u_init_alias`, `c_use` and `Atk.B` no longer catch it, because another entry of their
    // closure (`ImpR.InitAlias`'s `@[combinator_parenthesizer]`, `Atk.A`'s `@[term_elab atkK]`,
    // both `R` rows of step S4i) keeps their headers Assumed whatever the fault drops.
    let expected: std::collections::BTreeSet<&str> = [
        "u_init_quiet",
        "u_opt_dep",
        "u_init_let",
        "u_init_linter",
        "u_init_pext",
        "u_task_init",
        "use_simple",
        "r8_erase",
    ]
    .into_iter()
    .collect();
    assert_eq!(files, expected);
}

/// The planted fault `ToolchainMacrosNotExpanded` (step S4g, entry 2): `register_option` is not
/// expanded, so `ImpR.Opt` and `ImpR.OptDep` are `MacroNotExpanded` at their first command
/// (Lean: the option is declared and `syntax "zzopt"` makes `impROpt.commandZzopt_1`), and the
/// importers of their partial summaries are not known.
#[cfg(feature = "instrument-faults")]
#[test]
fn planted_toolchain_macros_not_expanded_is_caught() {
    use oxilean_syntax::frontend::FrontendFault;
    let (_, d) =
        runs(&|s| Frontend::new(layered(s)).with_fault(FrontendFault::ToolchainMacrosNotExpanded));
    eprintln!("ToolchainMacrosNotExpanded: {d:#?}");
    let files: std::collections::BTreeSet<&str> = d.iter().map(|(id, _)| id.as_str()).collect();
    for id in [
        "ImpR.Opt",
        "ImpR.OptDep",
        "u_opt",
        "ImpR.LinterSet",
        "u_linter_set",
    ] {
        assert!(files.contains(id), "{id} not caught: {files:?}");
    }
}

/// The planted fault `InitializerLetsAsCode` (step S4g, entry 3): a pure `let` of an
/// `initialize` block is taken for code, so `u_init_let` (whose import `ImpR.InitLet` binds a
/// fold with `let` before `registerSimplePersistentEnvExtension`, real Lean's probe: nothing
/// added) is the header gap instead of known.
#[cfg(feature = "instrument-faults")]
#[test]
fn planted_initializer_lets_as_code_is_caught() {
    use oxilean_syntax::frontend::FrontendFault;
    let (_, d) =
        runs(&|s| Frontend::new(layered(s)).with_fault(FrontendFault::InitializerLetsAsCode));
    eprintln!("InitializerLetsAsCode: {d:#?}");
    let files: std::collections::BTreeSet<&str> = d.iter().map(|(id, _)| id.as_str()).collect();
    let expected: std::collections::BTreeSet<&str> = ["u_init_let"].into_iter().collect();
    assert_eq!(files, expected);
}

/// The probe records of real Lean for the four fixture modules with initializers (step S4g,
/// entries 1 and 3), by module.
fn init_probe_records() -> std::collections::HashMap<Name, init_answers::ProbeRecord> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/frontend/init_probe");
    init_answers::read_probe_dir(&dir)
}

/// The header gap of importer `id` read over `summaries` by the shipped driver.
fn header_of(summaries: Vec<ModuleSummary>, id: &str) -> Option<StateGap> {
    let text = read(&dir().join("use").join(format!("{id}.lean")));
    let mut config = FileConfig::plain(&format!("{id}.lean"));
    config.main_module = Name::mk_simple(id);
    Frontend::new(layered(summaries))
        .parse_file(&text, &config)
        .header
        .after
        .unknown
}

/// **A measured answer never makes a state known** (step S4m, entry 1; finding F1 of the final
/// check of S4l, the orchestrator's correction of 2026-12-11 to D5 of the user-code decision).
/// Real Lean's probe records (made by `InitProbe.lean`, read by `mode_n/init_answers.rs`) still
/// answer `ImpR.InitQuiet` (an `initialize` outside the closed set that adds nothing) and
/// `ImpR.TaskInit` (an `initialize` that only starts a task: the record shows nothing written,
/// while real Lean runs the linter the task registers after every command of `u_task_init`).
/// The library takes no answer any more: both importers are the gap `UserCodeInForce` of their
/// import's initializer, and every file follows Lean up to its expected gap.
#[test]
fn probe_records_answer_but_lift_nothing() {
    let records = init_probe_records();
    assert_eq!(records.len(), 7, "{records:#?}");
    let alias = records
        .get(&Name::dotted("ImpR.InitAlias"))
        .expect("the record of ImpR.InitAlias");
    assert!(alias.ran && alias.init_entries == 1, "{alias:?}");
    assert_eq!(
        alias.changes,
        vec![(true, "alias".to_owned(), "impRiAlias".to_owned())]
    );
    let (summaries, d) = runs(&|s| Frontend::new(layered(s)));
    assert!(d.is_empty(), "{d:#?}");
    // What the records answer (evidence only): `ImpR.InitLet` and `ImpR.InitLinter` are not
    // answered since step S4l (their runs wrote `persistentEnvExtensionsRef` / `lintersRef`,
    // `plant`); `ImpR.TaskInit` is, because the probe cannot see the task.
    let answered = init_answers::answered(&records, &summaries, init_answers::DeriveFault::None);
    let expected: HashSet<Name> = [
        Name::dotted("ImpR.InitQuiet"),
        Name::dotted("ImpR.TaskInit"),
    ]
    .into_iter()
    .collect();
    assert_eq!(answered, expected);
    // The answered modules' importers stay behind their initializer.
    for (id, module) in [
        ("u_init_quiet", "ImpR.InitQuiet"),
        ("u_task_init", "ImpR.TaskInit"),
    ] {
        let gap = header_of(summaries.clone(), id).map(|g| g.cause);
        assert_eq!(gap, initializer_gap(module).map(|(_, c)| c), "{id}");
    }
    // Real Lean ran the task's linter in the importer.
    let lean = read(&dir().join("lean").join("u_task_init.txt"));
    assert!(lean.contains("USER LINTER ran"), "{lean}");
}

/// The planted fault `RegRowCallsIgnored` (step S4l, entry 3 (a); finding B2-F1): the calls of
/// `reg` rows outside the closed set are not looked for. Since step S4m an `Initializer` entry
/// is never lifted, and every initializer that calls such a row is one (it is not of the closed
/// set), so the fault no longer changes a status; it changes what the summary names: the
/// function `ImpR.InitPExt`'s `registerPersistentEnvExtension` stores (real Lean prints from its
/// `addImportedFn` in `u_init_pext`) is missing from the module's `user_code`, and the opt-in
/// count of `u_init_pext`'s header falls by one.
#[cfg(feature = "instrument-faults")]
#[test]
fn planted_reg_row_calls_ignored_is_caught() {
    use oxilean_syntax::frontend::FrontendFault;
    let stored = |summaries: &[ModuleSummary]| -> bool {
        summaries
            .iter()
            .find(|s| s.module == Name::dotted("ImpR.InitPExt"))
            .and_then(|s| s.user_code.as_ref())
            .is_some_and(|code| {
                code.iter().any(|c| {
                    matches!(
                        &c.entry,
                        UserCodeEntry::StoredFunction { registration, .. }
                            if *registration == Name::dotted("Lean.registerPersistentEnvExtension")
                    )
                })
            })
    };
    let (summaries, _) = runs(&|s| Frontend::new(layered(s)));
    assert!(
        stored(&summaries),
        "the stored function is named without the fault"
    );
    let (faulty_summaries, _) =
        runs(&|s| Frontend::new(layered(s)).with_fault(FrontendFault::RegRowCallsIgnored));
    assert!(!stored(&faulty_summaries), "RegRowCallsIgnored not caught");
}

/// The planted fault `StoredCodeUnchecked` (step S4h): the functions the closed-set
/// registrations store are taken for data, so the importers of modules whose initializers store
/// user code are taken for known: `u_init_let` (its import's trees are Lean's: the stored code
/// does nothing to the parser), `use_simple`, `r8_erase` and `c_use` (real Lean: the stored code
/// changes what they parse), and `Atk.B`'s own run.
#[cfg(feature = "instrument-faults")]
#[test]
fn planted_stored_code_unchecked_is_caught() {
    use oxilean_syntax::frontend::FrontendFault;
    let (_, d) =
        runs_assumed(&|s| Frontend::new(layered(s)).with_fault(FrontendFault::StoredCodeUnchecked));
    eprintln!("StoredCodeUnchecked: {d:#?}");
    let files: std::collections::BTreeSet<&str> = d.iter().map(|(id, _)| id.as_str()).collect();
    // Under the opt-in (step S4j) the dropped entries show as a header that is known where Lean
    // ran the stored function. `c_use` and `Atk.B` no longer catch it: `Atk.A`'s
    // `@[term_elab atkK]` (an `R` row) keeps their headers Assumed whatever the fault drops.
    let expected: std::collections::BTreeSet<&str> = ["u_init_let", "use_simple", "r8_erase"]
        .into_iter()
        .collect();
    assert_eq!(files, expected);
}

/// The planted fault of the derivation `LintersAccepted` (step S4h): a record that shows a
/// linter added answers its module. Since step S4m an answer lifts nothing in the library, so
/// the fault is caught on the derived set itself: `ImpR.InitLinter` is answered under it and
/// not without it.
#[cfg(feature = "instrument-faults")]
#[test]
fn planted_init_answer_linters_accepted_is_caught() {
    let records = init_probe_records();
    let (summaries, _) = runs(&|s| Frontend::new(layered(s)));
    let faulty = init_answers::answered(
        &records,
        &summaries,
        init_answers::DeriveFault::LintersAccepted,
    );
    eprintln!("LintersAccepted: {faulty:?}");
    assert!(faulty.contains(&Name::dotted("ImpR.InitLinter")));
    let right = init_answers::answered(&records, &summaries, init_answers::DeriveFault::None);
    assert!(!right.contains(&Name::dotted("ImpR.InitLinter")));
}

/// The planted fault of the derivation `PlantsIgnored` (step S4l, entry 3 (b)): the `wrote …
/// plant` lines of the records are not read, so `ImpR.InitLet` and `ImpR.InitLinter`, whose
/// initializers store functions in references of the toolchain, are answered.
#[cfg(feature = "instrument-faults")]
#[test]
fn planted_init_answer_plants_ignored_is_caught() {
    let records = init_probe_records();
    let (summaries, _) = runs(&|s| Frontend::new(layered(s)));
    let answered = init_answers::answered(
        &records,
        &summaries,
        init_answers::DeriveFault::PlantsIgnored,
    );
    eprintln!("PlantsIgnored: {answered:?}");
    assert!(answered.contains(&Name::dotted("ImpR.InitLet")));
    assert!(answered.contains(&Name::dotted("ImpR.InitLinter")));
    // Without the fault neither is answered.
    let right = init_answers::answered(&records, &summaries, init_answers::DeriveFault::None);
    assert!(!right.contains(&Name::dotted("ImpR.InitLet")));
    assert!(!right.contains(&Name::dotted("ImpR.InitLinter")));
}

/// **A record of the probe of step S4g lifts nothing** (step S4l, entry 3 (b)): the record of
/// `ImpR.InitQuiet` without its version line (what the probe of S4g wrote) answers nothing.
#[test]
fn records_of_the_old_probe_answer_nothing() {
    let mut records = init_probe_records();
    let quiet = Name::dotted("ImpR.InitQuiet");
    let (summaries, _) = runs(&|s| Frontend::new(layered(s)));
    let answered = init_answers::answered(&records, &summaries, init_answers::DeriveFault::None);
    assert!(answered.contains(&quiet));
    if let Some(r) = records.get_mut(&quiet) {
        r.version = None;
    }
    let answered = init_answers::answered(&records, &summaries, init_answers::DeriveFault::None);
    assert!(!answered.contains(&quiet), "{answered:?}");
}

/// The planted fault of the derivation (step S4g, entry 1): with the `alias` lines of the
/// records not read, `ImpR.InitAlias` (whose `initialize` registers `impRiAlias`) is answered.
/// Until step S4m the answer lifted its initializer and `u_init_alias` differed from Lean (the
/// test "what a wrong answer costs", removed with the function); since S4m the fault is caught
/// on the derived set.
#[cfg(feature = "instrument-faults")]
#[test]
fn planted_init_answer_aliases_ignored_is_caught() {
    let records = init_probe_records();
    let (summaries, _) = runs(&|s| Frontend::new(layered(s)));
    let faulty = init_answers::answered(
        &records,
        &summaries,
        init_answers::DeriveFault::AliasesIgnored,
    );
    eprintln!("AliasesIgnored: {faulty:?}");
    assert!(faulty.contains(&Name::dotted("ImpR.InitAlias")));
    let right = init_answers::answered(&records, &summaries, init_answers::DeriveFault::None);
    assert!(!right.contains(&Name::dotted("ImpR.InitAlias")));
}
