//! **The parts of one command** (step S4w, part B, package 3), checked against real Lean's
//! answers. A command can have several parts that Lean elaborates in order: `C₁ in C₂`, the
//! commands a macro of the file expands to, the elements of a `mutual` block. Three rules:
//!
//! - **G2-1**: the handlers of a part read the tables of the moment the tracker reaches it
//!   (the constants, aliases and namespaces the TEXT of the earlier parts made);
//! - **G2-2**: the section variables follow the scope operations of the elaboration, so a
//!   `variable`, `section`, `namespace` or `end` that a macro of the file makes counts;
//! - **the parts in Lean's order** (part 3b): what the HANDLERS of a part declared (a
//!   category's `quot`, a generated kind name), with the namespaces of its prefixes, stands in
//!   the tracker before the next part of the same command is elaborated;
//! - **R-3c** (part 3c, entry S4w-41): the expander of a later part reads the file's macro
//!   rules OF THE MOMENT (what the earlier parts added, a scope they opened or closed): a
//!   later part is expanded by the file's template or code only where that is the ONE entry
//!   in force for its kind; a newer rule of an earlier part makes it a named gap (the port
//!   does not run a `macro_rules` rule), never the template's known state;
//! - **R-3d** (part 3d, entry S4w-42): the elements of a `mutual` block share the moment
//!   before the first element for everything a handler concludes from presence, and the
//!   doubt about a generated name is asked for every element's declared names against every
//!   other element as if it stood, in both directions: a block in which it holds is the gap
//!   `GeneratedNameInDoubt` at the block's command, default and opt-in (the inputs `r3d` show
//!   Lean's own error at the block: they are gap rows, whose error lines are not compared).
//!
//! Inputs: `tests/fixtures/frontend/plain/use/{w3,w4,w11,g2,n3,r3c,r3d}_*.lean` (the names of the
//! step's record, so that Lean's saved answers stand byte for byte) and `pl_part_*.lean`,
//! Lean's output in `lean/`. What is compared, per row:
//!
//! - the status (known to the end, or the first gap at its command with its cause);
//! - for a row marked [`TREES`], every tree up to the gap against the goldparse record in
//!   `gold/` (the whole file where known, and where the opt-in passes over a user-code cause:
//!   the claim of the opt-in is Lean's tree to the end);
//! - for a file known to the end, Lean's error lines against the port's parse errors (in
//!   these inputs every elaboration error is dropped by `#guard_msgs (drop error)`, so
//!   Lean's error lines are its parse errors: a token that exists or does not shows there).
//!
//! `parts_fixtures_regenerate` asks real Lean again (`OXILEAN_LEAN_BIN`; skipped without it).

#[path = "common/mod.rs"]
mod common;
#[path = "plain_support/mod.rs"]
mod plain_support;

use oxilean_syntax::api::Severity;
use oxilean_syntax::frontend::plain::PlainCondition;
use oxilean_syntax::frontend::summary::ModuleSummary;
use oxilean_syntax::frontend::{FileConfig, FileOutput, Frontend, StateGapCause};
use oxilean_syntax::name::Name;
use plain_support::{
    check_status, compare_trees, dir, layered, module_summaries, read, Expected, NOT_PLAIN,
};

const DOUBT: &str = "GeneratedNameInDoubt";
const MNE: &str = "MacroNotExpanded";
const UNDECIDED: &str = "UndecidedParserName";
/// Part 3f: the sentence of the gap of a `mutual` block with a name that certainly stands
/// (rule R-3f-1), and of a block of definitions whose headers do not agree (rule R-3f-2).
const REFUSED: &str = "Lean refuses the block; what it keeps";
const MIX: &str = "do not agree";
/// The words of the gap of rule R-3g-1 (part 3g).
const NONREC: &str = "is written `nonrec`";
/// The words by which the doubt of a block says that a parent is read through a header of
/// the block (part 3g, the wrong form w2).
const PARENT_LOCAL: &str = "its inherited fields are not known";

/// The row has a goldparse record in `gold/`: its trees are compared.
const TREES: bool = true;
/// The row has none (the status; for a known file Lean's error lines).
const STATUS: bool = false;

/// The scaffolding of the record's five forms (`open Lean in @[macro k2] def km`): user code in
/// force, the gap of before the step, two commands behind the command with the parts.
const MASKED: Expected = Expected::GapAt(
    "open Lean in\n@[macro k2] def km",
    &["UserCodeInForce", "km"],
);
/// The same under the opt-in: passed over, the file is followed to its end.
const ASSUMED: Expected = Expected::GapAt(
    "open Lean in\n@[macro k2] def km",
    &["UserCodeAssumed", "km"],
);

/// The definition of `q` took a section variable: `q` is no parser constant, and the `syntax`
/// that names it is the landed gap of a written `variable` in the same place.
const VARIABLE_TAKEN: Expected = Expected::GapAt(
    "#guard_msgs (drop error) in\nsyntax \"fooQ \" q",
    &[NOT_PLAIN, UNDECIDED, "q"],
);

/// The scaffolding of a control (`@[macro fq] def fqm`): user code in force, the gap of before
/// the step.
const SCAFFOLDING: Expected = Expected::GapAt("@[macro fq] def fqm", &["UserCodeInForce"]);

/// The rows of the default run.
const ROWS: &[(&str, Expected, bool)] = &[
    // ---- G2-1: a later part reads what the text of an earlier part made.
    // `export N (pp) in syntax "kk" pp : term`: the alias of the moment gives `N.pp`, not the
    // root's `pp` (Lean: no message; the tree of `kk inN` is Lean's). Pinned from a run right
    // after G2-1 alone: known to the end, no doubt answered.
    ("w3_export_first", Expected::Known, TREES),
    ("w3_export_first_ctl", Expected::Known, TREES),
    // `def pp : Nat := 1 in syntax "kk" pp : term`: Lean refuses the `syntax` (`A.pp` is no
    // parser), `kk` is no token.
    ("w3_def_first", Expected::Known, TREES),
    ("w3_def_first_ctl", Expected::Known, TREES),
    // The first part NAMES its kind: the tracker holds the constant by the text alone.
    ("w3_name_in", Expected::Known, TREES),
    ("w3_name_in_ctl", Expected::Known, TREES),
    ("w3_only_named", Expected::Known, TREES),
    ("w3_renaming_named", Expected::Known, TREES),
    ("w3_export_named", Expected::Known, TREES),
    // G2-1 hands the first part's constant to the second part's handlers: the landed doubt
    // about a name Lean may have generated below it answers.
    (
        "w4_def_in",
        Expected::GapAt(
            "#guard_msgs (drop error) in\ndef ff",
            &[NOT_PLAIN, DOUBT, "ff.match_1"],
        ),
        STATUS,
    ),
    (
        "w4_two_parsers",
        Expected::GapAt(
            "#guard_msgs (drop error) in\n@[term_parser] def pA ",
            &[NOT_PLAIN, DOUBT, "pA.eq_1"],
        ),
        STATUS,
    ),
    // The design's control `goo.free` below the named kind `goo`: the same doubt (a cost).
    (
        "g2_ctl_named",
        Expected::GapAt(
            "syntax (name := goo) \"goo\" : term in",
            &[NOT_PLAIN, DOUBT, "goo.free"],
        ),
        STATUS,
    ),
    // ---- The free controls of the design.
    // A named kind, then a constant that is not below it (Lean: the parse error at the last
    // binder, the token exists).
    ("g2_ctl_free", Expected::Known, TREES),
    // The generated constant is the LAST part (`open … in syntax …`, `set_option … in`).
    ("g2_ctl_lastpart", Expected::Known, TREES),
    // `declare_syntax_cat Foo` as a command of its own, then `open Foo in syntax …`.
    ("g2_ctl_twocmd", Expected::Known, TREES),
    // ---- The parts in Lean's order: a part after a handler's constant.
    // `declare_syntax_cat Foo  open Foo` of one expansion inside `namespace A`: the `open`
    // takes the namespace `A.Foo` of the category's `A.Foo.quot` (Lean's linter says so in
    // `lean/`), not the root's `Foo` with its scoped `zzq`: `zzq` stays an identifier.
    ("w3_open", Expected::Known, TREES),
    ("w3_scoped", Expected::Known, TREES),
    ("w3_hiding", Expected::Known, TREES),
    // The same form with a namespace the later part does not need.
    ("w3_open_ctl", Expected::Known, TREES),
    ("w3_scoped_ctl", Expected::Known, TREES),
    ("w3_hiding_ctl", Expected::Known, TREES),
    // The five forms of the record without the scaffolding that masks them: `open Foo (quot)`,
    // `open Foo renaming quot → qq`, `export Foo (quot)`, and the two written with `in`: the
    // later `syntax … quot` takes the category's quotation parser `A.Foo.quot`.
    ("w3_only_nomac", Expected::Known, TREES),
    ("w3_renaming_nomac", Expected::Known, TREES),
    ("w3_export_nomac", Expected::Known, TREES),
    ("w3_export_in_nomac", Expected::Known, TREES),
    ("w3_open_in_nomac", Expected::Known, TREES),
    // The record's five forms and their controls: known up to the scaffolding's own gap, two
    // commands later (the opt-in follows them to the end, [`OPT_IN`]).
    ("w3_only", MASKED, TREES),
    ("w3_only_ctl", MASKED, TREES),
    ("w3_renaming", MASKED, TREES),
    ("w3_renaming_ctl", MASKED, TREES),
    ("w3_export", MASKED, TREES),
    ("w3_export_ctl", MASKED, TREES),
    ("w3_export_in", MASKED, TREES),
    ("w3_export_in_ctl", MASKED, TREES),
    ("w3_open_in", MASKED, TREES),
    ("w3_open_in_ctl", MASKED, TREES),
    // `syntax "foo" : term in @[term_parser] def termFoo.eq_1 …`: the handler's kind `termFoo`
    // stands before the second part, whose name is one Lean may have generated below it: the
    // landed doubt (Lean: no message, `zz2` is no token; never a registration).
    (
        "w4_in_first",
        Expected::GapAt(
            "#guard_msgs (drop error) in\nsyntax \"foo\" : term in",
            &[NOT_PLAIN, DOUBT, "termFoo.eq_1"],
        ),
        STATUS,
    ),
    // ---- G2-2: the section variables follow the elaboration.
    // A macro of the file makes the `variable` / the `section`; beside each the WRITTEN form
    // ([`WRITTEN_FORMS`]: the same first gap).
    ("w11_macvar", VARIABLE_TAKEN, STATUS),
    ("w11_wrvar", VARIABLE_TAKEN, STATUS),
    ("w11_macsec", VARIABLE_TAKEN, STATUS),
    ("w11_wrsec", VARIABLE_TAKEN, STATUS),
    // A macro-made `namespace` (closed by a written `end NS`): the variable is still in scope.
    ("w11_macns", VARIABLE_TAKEN, STATUS),
    // A macro-made `end`: the variable's scope ended, `q` is the parser `ident`, the token
    // `fooQ` exists (Lean: the parse error at the last binder).
    ("w11_macend", Expected::Known, TREES),
    // One expansion: `variable (x : Parser)`, then a definition that reads it.
    ("w11_macvardef", VARIABLE_TAKEN, STATUS),
    // The controls: no variable in scope at `q`; known up to the scaffolding's own gap.
    ("w11_macvar_ctl", SCAFFOLDING, STATUS),
    ("w11_macsec_ctl", SCAFFOLDING, STATUS),
    // ---- An earlier part adds a macro rule for a later part's kind: the gaps of before the
    // step stay (no route; pinned).
    (
        "n3_rule_ctl",
        Expected::GapAt("foo1", &["ElabCommandEffectUnknown", "commandFoo1"]),
        STATUS,
    ),
    (
        "n3_rule_in",
        Expected::GapAt(
            "macro_rules | `(foo1) => `(syntax \"zzq1\" : term) in",
            &["ElabCommandEffectUnknown", "commandFoo1"],
        ),
        STATUS,
    ),
    (
        "n3_rule_exp",
        Expected::GapAt("go2", &["MacroNotExpanded", "commandGo2"]),
        STATUS,
    ),
    (
        "n3_rule_export",
        Expected::GapAt(
            "macro_rules | `(export N (pp))",
            &["ElabCommandEffectUnknown", "Lean.Parser.Command.export"],
        ),
        STATUS,
    ),
    (
        "n3_rule_export_ctl",
        Expected::GapAt(
            "macro_rules | `(export N (qq))",
            &["ElabCommandEffectUnknown", "Lean.Parser.Command.export"],
        ),
        STATUS,
    ),
    // ==== PART 3c rows: begin
    // The hole of entry S4w-41: an earlier part adds a NEWER macro rule for a kind whose template
    // the file holds; Lean expands the later part by the newer rule (`zzold` is no token: no
    // message). The port does not run a `macro_rules` rule: the later part is not expanded, a
    // named gap.
    (
        "r3c_not_in",
        Expected::GapAt(
            "macro_rules | `(foo1) => `(def zzdummy := 1) in",
            &[MNE, "commandFoo1"],
        ),
        STATUS,
    ),
    // The same in a macro's list.
    (
        "r3c_not_list",
        Expected::GapAt(
            "both! macro_rules | `(foo1) => `(def zzdummy := 1) foo1",
            &[MNE, "commandFoo1"],
        ),
        STATUS,
    ),
    // The control: no newer rule; the template runs (Lean: the parse error at `zzold`).
    ("r3c_not_ctl", Expected::Known, TREES),
    // The kind's macro is CODE (`@[macro zza]`): user code in force at its attribute since fix
    // turn 6 of package 9; the opt-in run reaches the use.
    (
        "r3c_code_in",
        Expected::GapAt(
            "@[macro zza] def zzSetKind",
            &["UserCodeInForce", "attr: `macro,"],
        ),
        STATUS,
    ),
    // An earlier part adds `elab_rules` for the kind: user code in force (the landed cause). Under
    // the opt-in the file is followed to its end: `elabCommand` tries the macros first, the
    // template still runs (Lean: the parse error at `zzold`).
    (
        "r3c_elab_in",
        Expected::GapAt(
            "open Lean Elab Command in",
            &["UserCodeInForce", "elab_rules"],
        ),
        STATUS,
    ),
    // The newer rule does not match the later part's tree (Lean falls through to the template):
    // the port holds no form of the rule it could match, a gap.
    (
        "r3c_nomatch_in",
        Expected::GapAt(
            "macro_rules | `(foo1 2) => `(def zzdummy := 1) in",
            &[MNE, "commandFoo1_"],
        ),
        STATUS,
    ),
    // The later part stands inside another macro's expansion.
    (
        "r3c_nested_in",
        Expected::GapAt(
            "macro_rules | `(foo1) => `(def zzdummy := 1) in",
            &[MNE, "commandFoo1"],
        ),
        STATUS,
    ),
    // A list in a list.
    (
        "r3c_list_list",
        Expected::GapAt(
            "both! macro_rules | `(foo1) => `(def zzdummy := 1) both! foo1",
            &[MNE, "commandFoo1"],
        ),
        STATUS,
    ),
    // The order turned round: the first part is elaborated by the OLD rule, the rule comes behind
    // it: known, with Lean's trees.
    ("r3c_rev_list", Expected::Known, TREES),
    // The rule as a command of its own: the gap at the later command.
    (
        "r3c_not_ns",
        Expected::GapAt("foo1", &[MNE, "commandFoo1"]),
        STATUS,
    ),
    // A scoped rule and `open Foo in`: the activation of the first part puts the scoped rule in
    // force beside the template (package 9, rule R-9b): two entries, a gap.
    (
        "r3c_scoped_in",
        Expected::GapAt("open Foo in", &[MNE, "commandFoo1"]),
        STATUS,
    ),
    // A LOCAL rule in a section that an earlier part closes: gone at the later part, the template
    // runs (Lean: the parse error at `zzold`): known, with Lean's trees. Needs the recorded
    // operations played before the expander is asked.
    ("r3c_local_closed", Expected::Known, TREES),
    // The section still open at the later part: the local rule is in force, a gap.
    (
        "r3c_local_open",
        Expected::GapAt("both4! section local macro_rules", &[MNE, "commandFoo1"]),
        STATUS,
    ),
    // The checker's forms that were safe before: the newer rule and the template both make a
    // syntax.
    (
        "r3c_tmpl_in",
        Expected::GapAt(
            "macro_rules | `(foo1) => `(syntax \"zznew\" : term) in",
            &[MNE, "commandFoo1"],
        ),
        STATUS,
    ),
    // The template opens a namespace.
    (
        "r3c_open_list",
        Expected::GapAt(
            "both! macro_rules | `(foo1) => `(def zzdummy := 1) foo1",
            &[MNE, "commandFoo1"],
        ),
        STATUS,
    ),
    // A rule for the toolchain's kind `notation`, the later part a `notation`.
    (
        "r3c_notation_in",
        Expected::GapAt(
            "macro_rules | `(notation \"zzn\" => 5)",
            &["ElabCommandEffectUnknown", "Lean.Parser.Command.notation"],
        ),
        STATUS,
    ),
    // The same for `infixl`.
    (
        "r3c_infix_in",
        Expected::GapAt(
            "macro_rules | `(infixl:65",
            &["ElabCommandEffectUnknown", "Lean.Parser.Command.mixfix"],
        ),
        STATUS,
    ),
    // A rule for a kind whose macro an import holds.
    (
        "r3c_imported_in",
        Expected::GapAt(
            "macro_rules | `(declare_decidable_uint_quantifiers",
            &[
                "ElabCommandEffectUnknown",
                "commandDeclare_decidable_uint_quantifiers__",
            ],
        ),
        STATUS,
    ),
    // The landed guard's flag (checker A's finding 2): a handler's constant enters at the first
    // part, the tracker refuses the second (`open Nonexistent`), the third is a declaration whose
    // handler hands only a name the text carries: the guard's gap.
    (
        "r3c_guard_three",
        Expected::GapAt(
            "both3! syntax \"zzfoo\" : term open Nonexistent def zzd := 1",
            &["ElabCommandEffectUnknown", "commandBoth3!___"],
        ),
        STATUS,
    ),
    // Its control without the third part.
    (
        "r3c_guard_two",
        Expected::GapAt(
            "both! syntax \"zzfoo\" : term open Nonexistent",
            &["ElabCommandEffectUnknown", "commandBoth!__"],
        ),
        STATUS,
    ),
    // Checker B's note N1: two parser definitions in ONE `mutual` block, the second right below
    // the first. Lean: both parsers stand (the parse error at `zz3`). Since part 3d the doubt
    // about a generated name is asked between the elements and is not narrowed by generator:
    // the block is the gap (a named cost of rule R-3d; known with Lean's trees in part 3c).
    (
        "r3c_mut_parsers",
        Expected::GapAt("#guard_msgs (drop error) in", &[DOUBT, "zzpA.eq_1"]),
        STATUS,
    ),
    // ==== PART 3c rows: end
    // ==== PART 3d rows: begin
    // Rule R-3d (entry S4w-42). The matcher Lean generates below the first element while it
    // elaborates the block carries the second element's name: the parser does not stand (Lean:
    // `zz1` is no token). Before the part: known, with the parse error at `zz1`.
    (
        "r3c_mut_match",
        Expected::GapAt("#guard_msgs (drop error) in", &[DOUBT, "zzff.match_1"]),
        STATUS,
    ),
    // The same block without `#guard_msgs`: Lean's own words at the block.
    (
        "r3d_mut_msg",
        Expected::GapAt("mutual", &[DOUBT, "zzff.match_1"]),
        STATUS,
    ),
    // The other order: the declaration named `zzff.match_1` first.
    (
        "r3d_mut_rev",
        Expected::GapAt("mutual", &[DOUBT, "zzff.match_1"]),
        STATUS,
    ),
    // Two plain definitions, the second right below the first (Lean: both stand): a gap, the
    // same named cost as `r3c_mut_parsers`.
    (
        "r3c_mut_plain",
        Expected::GapAt("#guard_msgs (drop error) in", &[DOUBT, "zzg.eq_1"]),
        STATUS,
    ),
    // A block of inductive types, the first named as the recursor of the second.
    (
        "r3d_mut_ind",
        Expected::GapAt("mutual", &[DOUBT, "zzT.rec"]),
        STATUS,
    ),
    // Inside a namespace: the names asked are the full declared names.
    (
        "r3d_mut_ns",
        Expected::GapAt("mutual", &[DOUBT, "ZzN.zzff.match_1"]),
        STATUS,
    ),
    // Both elements `private`.
    (
        "r3d_mut_priv",
        Expected::GapAt("mutual", &[DOUBT, "_private", "zzff.match_1"]),
        STATUS,
    ),
    // A preamble and the common namespace of the elements' names: the rule is asked on the
    // block the tracker elaborates in the end (`namespace ZzM mutual … end end ZzM`).
    (
        "r3d_mut_pre",
        Expected::GapAt("mutual", &[DOUBT, "ZzM.zzff.match_1"]),
        STATUS,
    ),
    // The same two declarations as two parts of one command that is no block: the first
    // part's constant stands before the second part (part 3b), the landed question is heard.
    (
        "r3d_list_match",
        Expected::GapAt("both! def zzff", &[DOUBT, "zzff.match_1"]),
        STATUS,
    ),
    // ==== PART 3d rows: end
    // ==== PART 3e rows: begin
    // Part 3e, item A2 (run check 3c, finding F2). The start's one template of a kind of the
    // file is GONE at the later part (`both! end foo1` closes the section of the local macro):
    // Lean's "elaboration function for … has not been implemented", no token `zzold`.
    ("r3e_start_gone", Expected::Known, TREES),
    // Item A3 (the narrow reading, A8). An earlier part registers the kind `zzb`, a later part
    // is a node a code macro turns into that kind: Lean's five messages.
    // Since fix turn 6 of package 9 the gap of the macro's attribute (known until its fix turn
    // 5, equal to Lean; a cost).
    (
        "r3e_setkind_syntax",
        Expected::GapAt(
            "@[macro zza] def zzSetKind",
            &["UserCodeInForce", "attr: `macro,"],
        ),
        STATUS,
    ),
    // The same with a macro of the kind added by the earlier part: Lean runs it (the token
    // `zznew`).
    (
        "r3e_setkind_macro",
        Expected::GapAt(
            "@[macro zza] def zzSetKind",
            &["UserCodeInForce", "attr: `macro,"],
        ),
        STATUS,
    ),
    // What part 3d answers, held (the narrow reading, b10 and the named cost b6): a doubt
    // against a constant of an EARLIER command hits between the elements. Lean refuses the
    // first block and accepts the second. Since part 3f the first block (a theorem beside a
    // definition) is the gap of rule R-3f-2 before the pair question is asked; the second
    // (two theorems) still is the pair question's.
    (
        "r3e_block_earlier",
        Expected::GapAt("mutual", &[DOUBT, "zzh.match_1"]),
        STATUS,
    ),
    (
        "r3e_cost_block",
        Expected::GapAt("mutual", &[DOUBT, "zzh.match_1"]),
        STATUS,
    ),
    // Entry S4w-46 (part 3f, rule R-3f-1, in place of part 3e's rule R-3e-1): an element's
    // declared name CERTAINLY stands (a constant of the toolchain). Lean refuses the block
    // (its answers stay as recorded), but what it keeps and which error it gives is not
    // followed: the block is a named gap, no handler runs. Both orders, three elements,
    // inside a namespace, a `private` element against the public name, a block of inductive
    // types.
    (
        "r3e_refused_tc",
        Expected::GapAt("mutual", &[DOUBT, "Nat.add_comm", REFUSED]),
        STATUS,
    ),
    (
        "r3e_refused_tc_rev",
        Expected::GapAt("mutual", &[DOUBT, "Nat.add_comm", REFUSED]),
        STATUS,
    ),
    (
        "r3e_refused_three",
        Expected::GapAt("mutual", &[DOUBT, "Nat.add_comm", REFUSED]),
        STATUS,
    ),
    (
        "r3e_refused_ns",
        Expected::GapAt("mutual", &[DOUBT, "Nat.add_comm", REFUSED]),
        STATUS,
    ),
    (
        "r3e_refused_priv",
        Expected::GapAt("mutual", &[DOUBT, "Nat.add_comm", REFUSED]),
        STATUS,
    ),
    (
        "r3e_refused_ind",
        Expected::GapAt("mutual", &[DOUBT, "Nat.succ", REFUSED]),
        STATUS,
    ),
    // The name that stands is a constant of an EARLIER COMMAND of the file (not certain): the
    // landed gap of the registration; the second with the standing one `private`.
    (
        "r3e_refused_earlier",
        Expected::GapAt("mutual", &[DOUBT, "zzh"]),
        STATUS,
    ),
    (
        "r3e_refused_privst",
        Expected::GapAt("mutual", &[DOUBT, "zzq"]),
        STATUS,
    ),
    // Rule R-3e-2 (entry S4w-47): a name one element declares is held by the other (a
    // constructor, a field), both orders; and a member that stands from an earlier command.
    // For `r3e_holds_ctor` and `r3e_holds_ctor_rev` Lean refuses the WHOLE block ("Cannot
    // define an inductive type and a constructor with the same name `zzA.b`", at both
    // elements: `Lean/Elab/MutualInductive.lean:1606-1625`), not one of two declarations;
    // for the field rows the kernel refuses the projection and the types stay. The name in
    // doubt is held exactly ([`EXACT_DOUBT`]).
    (
        "r3e_holds_ctor",
        Expected::GapAt("mutual", &[DOUBT, "zzA.b"]),
        STATUS,
    ),
    (
        "r3e_holds_ctor_rev",
        Expected::GapAt("mutual", &[DOUBT, "zzA.b"]),
        STATUS,
    ),
    (
        "r3e_holds_field",
        Expected::GapAt("mutual", &[DOUBT, "zzS.b"]),
        STATUS,
    ),
    (
        "r3e_holds_field_rev",
        Expected::GapAt("mutual", &[DOUBT, "zzS.b"]),
        STATUS,
    ),
    (
        "r3e_member_earlier",
        Expected::GapAt("mutual", &[DOUBT, "zzA.b"]),
        STATUS,
    ),
    // ==== PART 3e rows: end
    // ==== PART 3f rows: begin
    // Rule R-3f-1. Lean keeps the `protected` mark of what passed its name check before the
    // refusing name (`applyVisibility`, `Lean/Elab/DeclModifiers.lean:251-253`): the later
    // `def zzA.foo` stands, but `open zzA` does not make `foo` a name of it, so Lean has NO
    // token `zzs7` (part 3e was known with it). A definition, a type, a constructor, a field.
    (
        "r3f_prot_def",
        Expected::GapAt("mutual", &[DOUBT, "Nat.add_comm", REFUSED]),
        STATUS,
    ),
    (
        "r3f_prot_type",
        Expected::GapAt("mutual", &[DOUBT, "Nat.succ", REFUSED]),
        STATUS,
    ),
    (
        "r3f_prot_ctor",
        Expected::GapAt("mutual", &[DOUBT, "Nat.succ", REFUSED]),
        STATUS,
    ),
    (
        "r3f_prot_field",
        Expected::GapAt("mutual", &[DOUBT, "Nat.succ", REFUSED]),
        STATUS,
    ),
    // The control without the block: known, Lean's parse error at the token.
    ("r3f_unprot_ctl", Expected::Known, STATUS),
    // An earlier element's name stands without being certain: Lean's error is THAT name's,
    // not the certain one's.
    (
        "r3f_m1_earlier",
        Expected::GapAt("mutual", &[DOUBT, "Nat.add_comm", REFUSED]),
        STATUS,
    ),
    // A CONSTRUCTOR that certainly stands (`Function.comp`; `Function` itself is only a
    // namespace): Lean refuses the block (no namespace `zzQ` behind it). The declared names
    // do not stand, so the gap is the pair question's, by the member (rule R-3e-2).
    (
        "r3f_ctor_certain",
        Expected::GapAt("mutual", &[DOUBT, "Function.comp"]),
        STATUS,
    ),
    // A block of ONE element whose name certainly stands: no pair question runs there.
    (
        "r3f_one_certain",
        Expected::GapAt("mutual", &[DOUBT, "Nat.add_comm", REFUSED]),
        STATUS,
    ),
    // Names that are only namespaces of the toolchain (`Function`, `Lean.Parser`), and a
    // `prelude` file that does not load the module of `List.reverse`: Lean accepts the
    // blocks, known.
    ("r3f_ns_only", Expected::Known, STATUS),
    ("r3f_prelude", Expected::Known, STATUS),
    // Rule R-3f-2 (entry S4w-50): the headers of a block of definitions do not agree. Lean
    // refuses the block whole ("invalid mutually recursive definitions, …"), no token.
    (
        "r3f_mix_thm",
        Expected::GapAt(
            "mutual",
            &[DOUBT, MIX, "cannot mix theorems and definitions"],
        ),
        STATUS,
    ),
    (
        "r3f_mix_partial",
        Expected::GapAt(
            "mutual",
            &[DOUBT, MIX, "cannot mix partial and non-partial definitions"],
        ),
        STATUS,
    ),
    (
        "r3f_mix_unsafe",
        Expected::GapAt(
            "mutual",
            &[DOUBT, MIX, "cannot mix unsafe and safe definitions"],
        ),
        STATUS,
    ),
    (
        "r3f_mix_example",
        Expected::GapAt(
            "mutual",
            &[DOUBT, MIX, "cannot mix examples and definitions"],
        ),
        STATUS,
    ),
    (
        "r3f_mix_noncomp",
        Expected::GapAt(
            "mutual",
            &[
                DOUBT,
                MIX,
                "cannot mix computable and non-computable definitions",
            ],
        ),
        STATUS,
    ),
    // A macro of the file makes the block; the second with a theorem named as a constant of
    // the toolchain (the name carries the macro's scopes).
    (
        "r3f_mix_macro",
        Expected::GapAt(
            "zzblock",
            &[DOUBT, MIX, "cannot mix theorems and definitions"],
        ),
        STATUS,
    ),
    (
        "r3f_mix_macro_std",
        Expected::GapAt("zzmk", &[DOUBT, MIX, "cannot mix theorems and definitions"]),
        STATUS,
    ),
    (
        "r3f_mix_univ",
        Expected::GapAt("mutual", &[DOUBT, MIX, "universe parameters mismatch"]),
        STATUS,
    ),
    // The controls: Lean accepts the block and the token enters. Two definitions, an
    // `abbrev` beside a definition, a block inside `noncomputable section`: known. A named
    // instance beside a definition and two `partial` definitions: the headers agree there
    // too (no gap of rule R-3f-2), and the port names the gap of a LANDED rule at the block
    // (the instance of a class of the toolchain, rule E1; a `partial` parser-typed
    // definition, which the port does not build).
    ("r3f_ctl_defs", Expected::Known, STATUS),
    (
        "r3f_ctl_instance",
        Expected::GapAt("mutual", &["ForeignInstance", "zzi"]),
        STATUS,
    ),
    ("r3f_ctl_abbrev", Expected::Known, STATUS),
    (
        "r3f_ctl_partial",
        Expected::GapAt(
            "mutual",
            &["NotImplemented", "`partial` parser-typed definition"],
        ),
        STATUS,
    ),
    ("r3f_ctl_ncsection", Expected::Known, STATUS),
    // ==== PART 3f rows: end
    // ==== PART 3g rows: begin
    // Rule R-3g-1: `nonrec` in a block of two or more definitions. Lean refuses the block in
    // the loop that makes the views, before any name is checked (`3:0 invalid use of
    // 'nonrec' modifier in 'mutual' block`, no token): the gap at the block.
    (
        "r3g_mix_nonrec",
        Expected::GapAt("mutual", &[DOUBT, NONREC]),
        STATUS,
    ),
    // A block of ONE definition with `nonrec`: Lean accepts it and the token enters. Rule
    // R-3g-1 does not answer (one element); the port names the gap of a LANDED rule for a
    // parser definition written `nonrec` (what runs is not known), a cost of that rule.
    (
        "r3g_ctl_nonrec_one",
        Expected::GapAt("mutual", &["WhatRuns", "nonrec"]),
        STATUS,
    ),
    // `nonrec theorem Nat.add_comm` beside a parser definition: Lean's error is the one of
    // `nonrec`, not "has already been declared": the gap is this rule's, asked before rule
    // R-3f-1 (the sentence is held).
    (
        "r3g_nonrec_certain",
        Expected::GapAt("mutual", &[DOUBT, NONREC]),
        STATUS,
    ),
    // The control of rule R-3f-2 that part 3f left: two `partial` definitions without a
    // parser. Lean accepts the block (no message; `open zzN in` passes).
    ("r3f_ctl_partial_ns", Expected::Known, STATUS),
    // The wrong form w2 of the check of part 3d (the block is not set on the pair copy):
    // the doubt of the name `zzB.default` says that the parent `Inhabited` may be read
    // through a header of the OTHER structure of the block; without the block on the copy
    // the sentence is not there (the states are equal). Lean refuses the block (the
    // parameters of the two types differ).
    (
        "r3g_parent_header",
        Expected::GapAt("mutual", &[DOUBT, "zzB.default", PARENT_LOCAL]),
        STATUS,
    ),
    // ==== PART 3g rows: end
];

/// Part 3f (finding F4 of the run check of part 3e): the rows whose gap is a doubt about a
/// name that is held EXACTLY (the shared matcher takes a cause by substring, so `zzA.b.c`
/// would pass for `zzA.b`).
const EXACT_DOUBT: &[(&str, &str)] = &[
    ("r3e_holds_ctor", "zzA.b"),
    ("r3e_holds_ctor_rev", "zzA.b"),
    ("r3e_holds_field", "zzS.b"),
    ("r3e_holds_field_rev", "zzS.b"),
    ("r3e_member_earlier", "zzA.b"),
    ("r3e_refused_tc", "Nat.add_comm"),
    ("r3e_refused_ind", "Nat.succ"),
    ("r3f_prot_def", "Nat.add_comm"),
    ("r3f_m1_earlier", "Nat.add_comm"),
    ("r3f_ctor_certain", "Function.comp"),
];

/// Part 3f (decision D3): the rows for which a predicted error that Lean's record does not
/// show is passed over, each with its reason. For every other row such an error is a
/// difference. The list is the one a run with an empty list gave (one row, in its default
/// run and under the opt-in).
const PREDICTED_NOT_SHOWN: &[(&str, &str)] = &[(
    "w3_def_first",
    "the command stands under `#guard_msgs (drop error) in`: Lean refuses the `syntax` of its \
     second part (\"unknown parser declaration/category/alias `pp`\") and the record drops \
     the error; the port predicts it",
)];

/// Part 3e: the rows whose input and Lean's answer (and gold record) are byte-for-byte copies
/// of the files of a check of this package (`check-3c/`, `check-n/`) or were asked under the
/// check's file name: Lean's messages and the private names of the file carry that name, so
/// the run is made under it. A regeneration answers a row under its own id: its entry is then
/// taken out.
const ASKED_AS: &[(&str, &str)] = &[
    ("r3e_setkind_syntax", "a8_setkind_syntax"),
    ("r3e_setkind_macro", "a8m_setkind_macro"),
    ("r3e_block_earlier", "b10_block_refused_earlier"),
    ("r3e_cost_block", "b6_cost_block"),
    ("r3e_refused_tc", "b9_block_refused_toolchain"),
    ("r3e_refused_tc_rev", "b9r_block_refused_toolchain_rev"),
    ("r3e_refused_three", "b16_three_refused"),
    ("r3e_refused_ind", "b15_block_ind_toolchain"),
    ("r3e_refused_earlier", "b11_block_refused_own"),
    ("r3e_holds_ctor", "b3_ctor_name"),
    ("r3e_holds_ctor_rev", "b3r_ctor_name_rev"),
    ("r3e_holds_field", "b4_field_name"),
    ("r3e_holds_field_rev", "b4r_field_name_rev"),
    // Part 3f: copies of the inputs of the narrow reading of part 3e (`check-n2/`) and of
    // its run check (`check-3e/`), with Lean's saved answers.
    ("r3f_prot_def", "q01_protected_syntax"),
    ("r3f_prot_type", "y1_protected_type"),
    ("r3f_prot_ctor", "y2_protected_ctor"),
    ("r3f_unprot_ctl", "q01d_unprotected_control"),
    ("r3f_ns_only", "p11"),
    ("r3f_prelude", "p12"),
    ("r3f_mix_macro_std", "p7"),
    ("r3f_m1_earlier", "m1a"),
    ("r3f_ctor_certain", "p13a"),
];

/// The file name (without `.lean`) Lean answered the row `id` under ([`ASKED_AS`]).
fn asked_as(id: &str) -> &str {
    ASKED_AS
        .iter()
        .find(|(row, _)| *row == id)
        .map_or(id, |(_, name)| name)
}

/// The rows run under the opt-in as well (a caller that assumes user code inert): the record's
/// five forms and their controls are followed to the end with Lean's trees; the gap of rule
/// G2-2 is no user-code cause and stays.
const OPT_IN: &[(&str, Expected, bool)] = &[
    ("w3_open", Expected::Known, TREES),
    ("w3_scoped", Expected::Known, TREES),
    ("w3_hiding", Expected::Known, TREES),
    ("w3_only", ASSUMED, TREES),
    ("w3_only_ctl", ASSUMED, TREES),
    ("w3_renaming", ASSUMED, TREES),
    ("w3_renaming_ctl", ASSUMED, TREES),
    ("w3_export", ASSUMED, TREES),
    ("w3_export_ctl", ASSUMED, TREES),
    ("w3_export_in", ASSUMED, TREES),
    ("w3_export_in_ctl", ASSUMED, TREES),
    ("w3_open_in", ASSUMED, TREES),
    ("w3_open_in_ctl", ASSUMED, TREES),
    ("w3_export_first", Expected::Known, TREES),
    ("w3_def_first", Expected::Known, TREES),
    ("w11_macvar", VARIABLE_TAKEN, STATUS),
    ("w11_macsec", VARIABLE_TAKEN, STATUS),
    // ==== PART 3c opt-in rows: begin
    (
        "r3c_not_in",
        Expected::GapAt(
            "macro_rules | `(foo1) => `(def zzdummy := 1) in",
            &[MNE, "commandFoo1"],
        ),
        STATUS,
    ),
    (
        "r3c_not_list",
        Expected::GapAt(
            "both! macro_rules | `(foo1) => `(def zzdummy := 1) foo1",
            &[MNE, "commandFoo1"],
        ),
        STATUS,
    ),
    ("r3c_not_ctl", Expected::Known, TREES),
    (
        "r3c_code_in",
        Expected::GapAt(
            "macro_rules | `(zzcmda) => `(def zzdummy := 1) in",
            &["ElabCommandEffectUnknown", "zza"],
        ),
        STATUS,
    ),
    (
        "r3c_elab_in",
        Expected::GapAt(
            "open Lean Elab Command in",
            &["UserCodeAssumed", "elab_rules"],
        ),
        TREES,
    ),
    ("r3c_local_closed", Expected::Known, TREES),
    (
        "r3c_guard_three",
        Expected::GapAt(
            "both3! syntax \"zzfoo\" : term open Nonexistent def zzd := 1",
            &["ElabCommandEffectUnknown", "commandBoth3!___"],
        ),
        STATUS,
    ),
    // ==== PART 3c opt-in rows: end
    // ==== PART 3d opt-in rows: begin
    // The doubt about a generated name is never passed over under the opt-in.
    (
        "r3c_mut_match",
        Expected::GapAt("#guard_msgs (drop error) in", &[DOUBT, "zzff.match_1"]),
        STATUS,
    ),
    (
        "r3d_mut_rev",
        Expected::GapAt("mutual", &[DOUBT, "zzff.match_1"]),
        STATUS,
    ),
    (
        "r3d_mut_ns",
        Expected::GapAt("mutual", &[DOUBT, "ZzN.zzff.match_1"]),
        STATUS,
    ),
    // ==== PART 3d opt-in rows: end
];

/// The pairs "a macro of the file makes the command" / "the command is written".
const WRITTEN_FORMS: &[(&str, &str)] = &[("w11_macvar", "w11_wrvar"), ("w11_macsec", "w11_wrsec")];

/// The module of the variable importer (`mkvar ident` in a section, then `def q`) and its
/// importer: `q` is no parser constant of the module's summary.
const VAR_MODULE: (&str, &str) = ("PlPartVarM", "PlPartVarM");
const VAR_IMPORTER: &str = "pl_part_imp_var";
/// The module with `w3_open`'s text (its run is known to the end) and its importer.
const OPEN_MODULE: &str = "PlPartOpenM";
const OPEN_IMPORTER: &str = "pl_part_imp_open";
/// `export N (pp)` as a command of its own (the written form of `w3_export_first`).
const EXPORT_WRITTEN: &str = "w3_export_first_wr";

fn run(frontend: &Frontend, folder: &str, id: &str) -> (String, FileOutput) {
    let text = read(&dir().join(folder).join(format!("{id}.lean")));
    let name = asked_as(id);
    let mut config = FileConfig::plain(&format!("{name}.lean"));
    config.main_module = Name::mk_simple(name);
    let out = frontend.parse_file(&text, &config);
    (text, out)
}

/// One error of the port: its place `line:column`, its text, whether the effect predicts it
/// (else it is a message of the port's parser).
type PortError = (String, String, bool);

/// **The comparison of the errors, as a pure function** (part 3e, item A2; part 3f, decision
/// D3 and finding F3 of the run check of part 3e). Lean's errors (`place`, `text`) in their
/// order against the port's in the order of the commands, per command the parser's messages,
/// then the errors the effect predicts:
/// - a message of the port's parser is equal to Lean's next error in place and text;
/// - a predicted error is equal in TEXT, and Lean's place does not lie before the command's
///   start, where the port places it (Lean places it at the node: `r3e_start_gone` 5:10
///   against 5:0, `r3c_guard_three` 4:34 against 4:0);
/// - every error of Lean has to be matched, and every error of the port, of its parser or
///   predicted; only with `passes_over` (a row of [`PREDICTED_NOT_SHOWN`]) is a predicted
///   error that Lean's record does not show passed over.
fn errors_match(lean: &[(String, String)], ours: &[PortError], passes_over: bool) -> bool {
    let place = |at: &str| -> Option<(usize, usize)> {
        let (line, column) = at.split_once(':')?;
        Some((line.parse().ok()?, column.parse().ok()?))
    };
    let mut next = 0;
    for (at, text) in lean {
        let equal = |(p, t, predicted): &PortError| {
            if *predicted {
                t == text && place(p) <= place(at)
            } else {
                p == at && t == text
            }
        };
        // The port's next error; with `passes_over`, behind the predicted ones that are not
        // this error of Lean.
        let mut i = next;
        while passes_over && ours.get(i).is_some_and(|e| e.2 && !equal(e)) {
            i += 1;
        }
        if !ours.get(i).is_some_and(equal) {
            return false;
        }
        next = i + 1;
    }
    ours[next..]
        .iter()
        .all(|(_, _, predicted)| passes_over && *predicted)
}

/// Lean's error lines of `lean/{id}.txt` (`<file>:<line>:<column>: error: <text>`) against the
/// errors of the run ([`errors_match`] says what is compared).
fn parse_error_differences(id: &str, out: &FileOutput) -> Vec<String> {
    let recorded = read(&dir().join("lean").join(format!("{id}.txt")));
    let file = format!("{}.lean:", asked_as(id));
    let lean: Vec<(String, String)> = recorded
        .lines()
        .filter_map(|l| {
            let (at, text) = l.strip_prefix(&file)?.split_once(": error: ")?;
            Some((at.to_string(), text.to_string()))
        })
        .collect();
    let mut ours: Vec<PortError> = Vec::new();
    for c in &out.commands {
        for (messages, predicted) in [(&c.output.messages, false), (&c.effect_messages, true)] {
            for m in messages.iter().filter(|m| m.severity == Severity::Error) {
                let at = format!("{}:{}", m.position.line, m.position.column);
                ours.push((at, m.data.to_string(), predicted));
            }
        }
    }
    let passes_over = PREDICTED_NOT_SHOWN.iter().any(|(row, _)| *row == id);
    if errors_match(&lean, &ours, passes_over) {
        Vec::new()
    } else {
        vec![format!("{id}: errors: lean {lean:?}, ours {ours:?}")]
    }
}

/// The name of the run's gap when its cause is a doubt about a name.
fn doubt_name(out: &FileOutput) -> Option<String> {
    match plain_support::gap_of(out)?.cause {
        StateGapCause::ContextNotPlain {
            condition: PlainCondition::GeneratedNameInDoubt { name, .. },
            ..
        } => Some(name.to_string()),
        _ => None,
    }
}

/// The differences of the file `use/{id}.lean` from the expectation (the module doc).
fn row_differences(frontend: &Frontend, id: &str, exp: Expected, trees: bool) -> Vec<String> {
    let (text, out) = run(frontend, "use", id);
    let mut differences = Vec::new();
    let upto = check_status(id, &out, &text, exp, &mut differences);
    // A user-code cause the opt-in passed over is no gap: the file is followed to its end.
    let assumed = matches!(exp, Expected::GapAt(_, words) if words.contains(&"UserCodeAssumed"));
    let upto = if assumed { None } else { upto };
    if trees {
        let gold = dir().join("gold").join(format!("{id}.jsonl"));
        compare_trees(id, &out, &gold, upto, &mut differences);
    }
    if assumed || matches!(exp, Expected::Known) {
        differences.extend(parse_error_differences(id, &out));
    }
    if let Some((_, name)) = EXACT_DOUBT.iter().find(|(row, _)| *row == id) {
        let ours = doubt_name(&out);
        if ours.as_deref() != Some(*name) {
            differences.push(format!(
                "{id}: the name in doubt: expected exactly {name:?}, ours {ours:?}"
            ));
        }
    }
    differences
}

/// The cause of the first gap of a run with the index of its command (`None`: the header).
fn first_gap(out: &FileOutput) -> Option<(Option<usize>, String)> {
    plain_support::gap_of(out).map(|g| (g.command_index, format!("{:?}", g.cause)))
}

/// The importer of the variable module: the module's own run is known with Lean's trees, and
/// the importer's `syntax "fooQ " q : term` does not take `q` for a parser.
fn variable_importer(frontend_of: &dyn Fn(Vec<ModuleSummary>) -> Frontend) -> Vec<String> {
    let mut out = Vec::new();
    let summaries = module_summaries(&[VAR_MODULE], frontend_of, &mut out);
    out.extend(row_differences(
        &frontend_of(summaries),
        VAR_IMPORTER,
        VARIABLE_TAKEN,
        STATUS,
    ));
    out
}

/// The importer of the module with `w3_open`'s text: the module's run is known to the end
/// (its two-part command is followed), so its summary is whole and the importer is known.
fn open_importer(frontend_of: &dyn Fn(Vec<ModuleSummary>) -> Frontend) -> Vec<String> {
    let mut out = Vec::new();
    let (text, module) = run(&frontend_of(Vec::new()), "src", OPEN_MODULE);
    check_status(OPEN_MODULE, &module, &text, Expected::Known, &mut out);
    let frontend = frontend_of(vec![ModuleSummary::of_run(&module)]);
    out.extend(row_differences(
        &frontend,
        OPEN_IMPORTER,
        Expected::Known,
        STATUS,
    ));
    out
}

/// A macro-made command and the written one give the same first gap (command and cause).
fn written_form_differences(frontend: &Frontend, made: &str, written: &str) -> Vec<String> {
    let (_, a) = run(frontend, "use", made);
    let (_, b) = run(frontend, "use", written);
    let (a, b) = (first_gap(&a), first_gap(&b));
    if a == b && a.is_some() {
        Vec::new()
    } else {
        vec![format!("{made}: {a:?}\n{written}: {b:?}")]
    }
}

/// The differences of every row, under its label.
fn differences(frontend_of: &dyn Fn(Vec<ModuleSummary>) -> Frontend) -> Vec<(String, Vec<String>)> {
    let plain = frontend_of(Vec::new());
    let assumed = frontend_of(Vec::new()).assume_user_code(true);
    let mut out = Vec::new();
    for &(id, exp, trees) in ROWS {
        out.push((id.to_string(), row_differences(&plain, id, exp, trees)));
    }
    for &(id, exp, trees) in OPT_IN {
        let label = format!("{id} (opt-in)");
        out.push((label, row_differences(&assumed, id, exp, trees)));
    }
    for &(made, written) in WRITTEN_FORMS {
        out.push((
            format!("{made} = {written}"),
            written_form_differences(&plain, made, written),
        ));
    }
    out.push((VAR_IMPORTER.to_string(), variable_importer(frontend_of)));
    out.push((OPEN_IMPORTER.to_string(), open_importer(frontend_of)));
    out
}

#[test]
fn the_parts_of_a_command_follow_lean() {
    let out: Vec<String> = differences(&|s| Frontend::new(layered(s)))
        .into_iter()
        .flat_map(|(label, d)| d.into_iter().map(move |l| format!("{label}: {l}")))
        .collect();
    assert!(out.is_empty(), "differences:\n{}", out.join("\n"));
}

/// Part 3f (findings F3 and F5 of the run check of part 3e: the wrong forms w10 and w11): the
/// comparison of the errors in each direction, on lists made here.
#[test]
fn the_comparison_of_the_errors_holds_each_direction() {
    let e = |at: &str, text: &str| (at.to_string(), text.to_string());
    let parser = |at: &str, text: &str| (at.to_string(), text.to_string(), false);
    let predicted = |at: &str, text: &str| (at.to_string(), text.to_string(), true);
    for passes_over in [false, true] {
        // Equal lists; no error on either side.
        assert!(errors_match(&[], &[], passes_over));
        assert!(errors_match(
            &[e("3:9", "unexpected token")],
            &[parser("3:9", "unexpected token")],
            passes_over
        ));
        // A message of the port's parser that Lean does not have (w11): alone, behind a
        // matched one, before a matched one.
        assert!(!errors_match(
            &[],
            &[parser("3:9", "unexpected token")],
            passes_over
        ));
        assert!(!errors_match(
            &[e("3:9", "a")],
            &[parser("3:9", "a"), parser("4:0", "b")],
            passes_over
        ));
        assert!(!errors_match(
            &[e("4:0", "b")],
            &[parser("3:9", "a"), parser("4:0", "b")],
            passes_over
        ));
        // An error of Lean that nothing matches (w10): alone, behind a matched one.
        assert!(!errors_match(&[e("3:9", "a")], &[], passes_over));
        assert!(!errors_match(
            &[e("3:9", "a"), e("4:0", "b")],
            &[parser("3:9", "a")],
            passes_over
        ));
        // A parser's message is equal in place AND text.
        assert!(!errors_match(
            &[e("3:9", "a")],
            &[parser("3:8", "a")],
            passes_over
        ));
        assert!(!errors_match(
            &[e("3:9", "a")],
            &[parser("3:9", "b")],
            passes_over
        ));
        // A predicted error: equal in text, Lean's place not before the port's.
        assert!(errors_match(
            &[e("5:10", "a")],
            &[predicted("5:0", "a")],
            passes_over
        ));
        assert!(errors_match(
            &[e("5:0", "a")],
            &[predicted("5:0", "a")],
            passes_over
        ));
        assert!(!errors_match(
            &[e("5:10", "a")],
            &[predicted("6:0", "a")],
            passes_over
        ));
        assert!(!errors_match(
            &[e("5:10", "a")],
            &[predicted("5:0", "b")],
            passes_over
        ));
        // The order: Lean's errors in their order against the port's.
        assert!(!errors_match(
            &[e("3:9", "a"), e("5:10", "b")],
            &[predicted("5:0", "b"), parser("3:9", "a")],
            passes_over
        ));
    }
    // A predicted error that Lean's record does not show: a difference, but for a row of the
    // explicit list; before a matched error, between two, at the end.
    let lean = [e("3:9", "a"), e("7:2", "c")];
    let ours = [
        predicted("2:0", "x"),
        parser("3:9", "a"),
        predicted("5:0", "y"),
        predicted("7:0", "c"),
        predicted("8:0", "z"),
    ];
    assert!(errors_match(&lean, &ours, true));
    assert!(!errors_match(&lean, &ours, false));
    assert!(errors_match(&[], &[predicted("2:0", "x")], true));
    assert!(!errors_match(&[], &[predicted("2:0", "x")], false));
    // The list never excuses a message of the parser.
    assert!(!errors_match(
        &[],
        &[predicted("2:0", "x"), parser("3:9", "a")],
        true
    ));
}

/// The summary of `export N (pp) in syntax "kk" pp : term` holds what the summary of the
/// written form holds (`export N (pp)` as a command of its own): the alias `A.pp ↦ N.pp` and
/// the same possible targets, as lists and as sets. Both runs are known to the end.
#[test]
fn the_export_of_a_first_part_is_summarized_as_the_written_one() {
    let frontend = Frontend::new(layered(Vec::new()));
    let (_, first) = run(&frontend, "use", "w3_export_first");
    let (_, written) = run(&frontend, "use", EXPORT_WRITTEN);
    assert_eq!(first_gap(&first), None);
    assert_eq!(first_gap(&written), None);
    let (first, written) = (
        ModuleSummary::of_run(&first),
        ModuleSummary::of_run(&written),
    );
    let alias = format!("{:?}", first.exports);
    assert!(
        alias.contains("A.pp") && alias.contains("N.pp"),
        "exports: {alias}"
    );
    assert_eq!(first.exports, written.exports);
    assert_eq!(first.possible_exports, written.possible_exports);
    assert_eq!(first.possible_export_sets, written.possible_export_sets);
}

/// The planted faults of the rules, each with the rows it changes and no other.
#[cfg(feature = "instrument-faults")]
#[test]
fn part_faults_are_caught() {
    use oxilean_syntax::frontend::FrontendFault;
    let strs = |ids: &[&str]| ids.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let mut wrong = Vec::new();
    for (fault, caught) in [
        // The handlers read the tables of before the command: the constant, the alias of the
        // first part are not seen (`kk` registers, the root's `pp` is taken), and the doubt
        // below the first part's constant is not raised.
        (
            FrontendFault::LeafTablesBeforeCommand,
            strs(&[
                "w3_export_first",
                "w3_def_first",
                "w3_export_first (opt-in)",
                "w3_def_first (opt-in)",
                "w4_def_in",
                "w4_two_parsers",
                "g2_ctl_named",
                "w4_in_first",
                // Part 3d (case 7): the two declarations of a list; the second part's handler
                // must see the first part's declaration to hear the doubt.
                "r3d_list_match",
            ]),
        ),
        // The handlers' constants enter behind the whole command (the form of before the
        // step): the later part of the same command does not see them. `open Foo` takes the
        // root's `Foo` (its scoped `zzq` becomes a token), the later `syntax … quot` the
        // root's `Foo.quot`, and the doubt below the generated kind `termFoo` is not raised.
        // The controls need no handler constant. The record's five forms stop one command
        // earlier, at the later `syntax`, and so do their `_nomac` twins, known without the
        // fault: the root's `Foo.quot` is written into the definition and read there again,
        // where `A.Foo.quot`, which has entered by then, is nearer (the gap of entry S4w-91;
        // without the fault the item is `A.Foo.quot` itself). What the fault makes wrong and
        // known: the token `zzq` of `w3_open`, `w3_scoped`, `w3_hiding`, and `w4_in_first`.
        (
            FrontendFault::HandlerConstantsBehindCommand,
            strs(&[
                "w3_open",
                "w3_scoped",
                "w3_hiding",
                "w3_only_nomac",
                "w3_renaming_nomac",
                "w3_export_nomac",
                "w3_export_in_nomac",
                "w3_open_in_nomac",
                "w3_only",
                "w3_renaming",
                "w3_export",
                "w3_export_in",
                "w3_open_in",
                "w4_in_first",
                "w3_open (opt-in)",
                "w3_scoped (opt-in)",
                "w3_hiding (opt-in)",
                "w3_only (opt-in)",
                "w3_renaming (opt-in)",
                "w3_export (opt-in)",
                "w3_export_in (opt-in)",
                "w3_open_in (opt-in)",
            ]),
        ),
        // They enter between the parts without the namespaces of their prefixes: `A.Foo` is
        // no namespace for the later `open` / `export` (nor for the `open Foo in` of the next
        // command, `g2_ctl_twocmd`); the constant itself is there (`w4_in_first` stays). The
        // five forms, their twins and `g2_ctl_twocmd` stop as under the fault above; wrong and
        // known are `w3_open`, `w3_scoped`, `w3_hiding`.
        (
            FrontendFault::HandlerConstantsWithoutNamespaces,
            strs(&[
                "g2_ctl_twocmd",
                "w3_open",
                "w3_scoped",
                "w3_hiding",
                "w3_only_nomac",
                "w3_renaming_nomac",
                "w3_export_nomac",
                "w3_export_in_nomac",
                "w3_open_in_nomac",
                "w3_only",
                "w3_renaming",
                "w3_export",
                "w3_export_in",
                "w3_open_in",
                "w3_open (opt-in)",
                "w3_scoped (opt-in)",
                "w3_hiding (opt-in)",
                "w3_only (opt-in)",
                "w3_renaming (opt-in)",
                "w3_export (opt-in)",
                "w3_export_in (opt-in)",
                "w3_open_in (opt-in)",
            ]),
        ),
        // The tracker has them, the HANDLERS of the later part read the tables of before the
        // entering: the tracker's own `open` and `export` are right, the doubt the later
        // part's handler raises below the generated kind is not.
        (
            FrontendFault::LaterHandlerBeforeEntering,
            strs(&["w4_in_first"]),
        ),
        // The constants stand in the tables BEFORE the leaf's own handler ran: the handler
        // meets its own constant as an earlier declaration (the doubt "Lean refused one of the
        // two declarations", a kind `commandMkvar__1` for `commandMkvar_`, a parser constant
        // that is no longer decided). The list is the one a run gave; every other row of the
        // file stays as it is.
        (
            FrontendFault::OwnHandlerConstantsFirst,
            strs(&[
                "w3_export_first",
                "w3_export_first_ctl",
                "w3_def_first",
                "w3_def_first_ctl",
                "w3_name_in",
                "w3_name_in_ctl",
                "w3_only_named",
                "w3_renaming_named",
                "w3_export_named",
                "w4_two_parsers",
                "g2_ctl_free",
                "g2_ctl_lastpart",
                "g2_ctl_twocmd",
                "w3_open",
                "w3_scoped",
                "w3_hiding",
                "w3_open_ctl",
                "w3_scoped_ctl",
                "w3_hiding_ctl",
                "w3_only_nomac",
                "w3_renaming_nomac",
                "w3_export_nomac",
                "w3_export_in_nomac",
                "w3_open_in_nomac",
                "w3_only",
                "w3_only_ctl",
                "w3_renaming",
                "w3_renaming_ctl",
                "w3_export",
                "w3_export_ctl",
                "w3_export_in",
                "w3_export_in_ctl",
                "w3_open_in",
                "w3_open_in_ctl",
                "w11_macend",
                "w11_macvar_ctl",
                "w11_macsec_ctl",
                "w3_open (opt-in)",
                "w3_scoped (opt-in)",
                "w3_hiding (opt-in)",
                "w3_only (opt-in)",
                "w3_only_ctl (opt-in)",
                "w3_renaming (opt-in)",
                "w3_renaming_ctl (opt-in)",
                "w3_export (opt-in)",
                "w3_export_ctl (opt-in)",
                "w3_export_in (opt-in)",
                "w3_export_in_ctl (opt-in)",
                "w3_open_in (opt-in)",
                "w3_open_in_ctl (opt-in)",
                "w3_export_first (opt-in)",
                "w3_def_first (opt-in)",
                "pl_part_imp_var",
                "pl_part_imp_open",
                // Part 3c: the control `def zzdummy := 1 in foo1` (the declaration meets itself),
                // the definition of the macro function of `r3c_code_in` (in the opt-in's run; in
                // the default run its attribute is the gap), and the rows that
                // compare trees (the kind of a `macro` command gets the index 1:
                // `commandBoth!___1`). The block of `r3c_mut_parsers` left this list in part
                // 3d: it is the gap of rule R-3d with or without this fault.
                "r3c_not_ctl",
                "r3c_rev_list",
                "r3c_local_closed",
                "r3c_not_ctl (opt-in)",
                "r3c_code_in (opt-in)",
                "r3c_elab_in (opt-in)",
                "r3c_local_closed (opt-in)",
                "r3e_start_gone",
                "r3e_refused_privst",
                "r3e_member_earlier",
                // Part 3f: the rows with a definition whose handler declares its own constant
                // before a gap of the row (a plain definition; a known block of definitions).
                "r3f_unprot_ctl",
                "r3f_m1_earlier",
                "r3f_ns_only",
                "r3f_ctl_defs",
                "r3f_ctl_instance",
                "r3f_ctl_abbrev",
                "r3f_ctl_ncsection",
                // Part 3g: the block of one parser definition written `nonrec` (the doubt of
                // its own constant in place of the landed gap of the modifier).
                "r3g_ctl_nonrec_one",
            ]),
        ),
        // ==== PART 3c faults: begin
        // Part 3c (rule R-3c, entry S4w-41). The expander keeps the file's rules of before the
        // command for the whole command (the form before the part): a later part of a kind of the
        // file is expanded by its template although an earlier part of the command added a newer
        // rule. Every command is then known, with the token `zzold` that Lean does not have
        // (`r3c_tmpl_in`: the cause of before the part, `MacroScopeUnknown`, in place of the
        // rule's). Not in the list: `r3c_open_list` (the port does not expand the template
        // `open Foo` in either form) and the rows whose later part was a gap before.
        (
            FrontendFault::ExpanderRulesOfCommandStart,
            strs(&[
                "r3c_not_in",
                "r3c_not_list",
                "r3c_nomatch_in",
                "r3c_nested_in",
                "r3c_list_list",
                "r3c_local_open",
                "r3c_tmpl_in",
                "r3c_not_in (opt-in)",
                "r3c_not_list (opt-in)",
                // `r3c_code_in` left this list in package 9: its macro is code, which the port
                // does not run (fix turn 6), so there is no template of the start to keep.
                "r3e_start_gone",
                // Since package 9 (rule R-9b) the scoped rule of `Foo` is in force only where
                // `Foo` is active: not at the command's start, so the rules of the start hold
                // the template alone and expand the later part (before the package the scoped
                // rule counted at every level and the row was a gap under the fault too).
                "r3c_scoped_in",
            ]),
        ),
        // Part 3c (rule R-3c). The expander is asked about a node before the recorded scope
        // operations of the earlier parts are played: the local rule of a section that an earlier
        // part closed still counts, and the later part is a gap in place of Lean's state.
        (
            FrontendFault::ExpanderBeforePendingScopes,
            strs(&[
                "r3c_local_closed",
                "r3c_local_closed (opt-in)",
                "r3e_start_gone",
                // Since package 9 (rule R-9b): the `open Foo` of the first part is not played
                // when the expander is asked, so the scoped rule is not yet in force and the
                // template expands the later part.
                "r3c_scoped_in",
            ]),
        ),
        // Part 3c (the landed guard; checker A's finding 2). The flag is decided by the last leaf
        // that handed constants: the declaration behind the refused `open` unsets it and the
        // command is known.
        (
            FrontendFault::GuardFlagLastLeaf,
            strs(&["r3c_guard_three", "r3c_guard_three (opt-in)"]),
        ),
        // Part 3c (the landed guard). The driver asks the flag of the observer's tracker (the
        // moment of a leaf, whose flag is never set): the guard does not speak.
        (
            FrontendFault::GuardAsksLeafMoment,
            strs(&[
                "r3c_guard_three",
                "r3c_guard_two",
                "r3c_guard_three (opt-in)",
            ]),
        ),
        // Part 3c (the landed guard). The guard never speaks.
        (
            FrontendFault::GuardSilent,
            strs(&[
                "r3c_guard_three",
                "r3c_guard_two",
                "r3c_guard_three (opt-in)",
            ]),
        ),
        // ==== PART 3c faults: end
        // ==== PART 3d faults: begin
        // Part 3d (rule R-3d, entry S4w-42). The doubt is not asked between the elements of a
        // block (the form before the part): the block is known.
        (
            FrontendFault::MutualDoubtNotAsked,
            strs(&[
                "r3c_mut_parsers",
                "r3c_mut_match",
                "r3d_mut_msg",
                "r3d_mut_rev",
                "r3c_mut_plain",
                "r3d_mut_ind",
                "r3d_mut_ns",
                "r3d_mut_priv",
                "r3d_mut_pre",
                "r3c_mut_match (opt-in)",
                "r3d_mut_rev (opt-in)",
                "r3d_mut_ns (opt-in)",
                // `r3e_block_earlier` left this list and the next in part 3f: its block is a
                // theorem beside a definition, the gap of rule R-3f-2 with or without the
                // pair question.
                "r3e_cost_block",
                "r3e_holds_ctor_rev",
                "r3e_holds_field_rev",
                "r3e_member_earlier",
                "r3f_ctor_certain",
                "r3g_parent_header",
            ]),
        ),
        // Part 3d. It is asked only against the elements before the asked one in the text.
        (
            FrontendFault::MutualDoubtEarlierOnly,
            strs(&[
                "r3d_mut_rev",
                "r3d_mut_ind",
                "r3d_mut_rev (opt-in)",
                "r3e_cost_block",
                "r3e_member_earlier",
                "r3g_parent_header",
            ]),
        ),
        // Part 3d. The name asked is the element's name as written, not the full declared name
        // (the namespace of the block, the common namespace of the elements' names). The
        // private block `r3d_mut_priv` stays a gap under it: the written `zzff.match_1` is
        // refused through the other form of the name, the private `zzff` standing.
        (
            FrontendFault::MutualDoubtByText,
            strs(&[
                "r3d_mut_ns",
                "r3d_mut_pre",
                "r3d_mut_ns (opt-in)",
                "r3e_member_earlier",
                "r3f_ctor_certain",
            ]),
        ),
        // ==== PART 3d faults: end
        // ==== PART 3e faults: begin
        // Entry S4w-46 (part 3f, rule R-3f-1). The check of a name that certainly stands is
        // not made. The block of ONE element (`r3f_one_certain`) is then KNOWN, without
        // Lean's error: the form before part 3e, where the registration skips the
        // declaration. The blocks of two or more stay gaps with another sentence, which the
        // rows hold: a theorem beside a definition is then the gap of rule R-3f-2 (the
        // headers do not agree), a block of types the pair question's (clause (b) of rule
        // R-3e-2 holds the toolchain's name on the pair copy; note N1 of the run check of
        // part 3e).
        (
            FrontendFault::MutualRefusedElementSkippedOnly,
            strs(&[
                "r3f_one_certain",
                "r3e_refused_tc",
                "r3e_refused_tc_rev",
                "r3e_refused_three",
                "r3e_refused_ns",
                "r3e_refused_priv",
                "r3e_refused_ind",
                "r3f_prot_def",
                "r3f_prot_type",
                "r3f_prot_ctor",
                "r3f_prot_field",
                "r3f_m1_earlier",
            ]),
        ),
        // Part 3f (rule R-3f-2, entry S4w-50). The headers of a block of definitions are not
        // compared (the form before the part): the block is KNOWN with its handlers run, the
        // token enters where Lean has none.
        (
            FrontendFault::MutualHeaderMixNotAsked,
            strs(&[
                "r3f_mix_thm",
                "r3f_mix_partial",
                "r3f_mix_unsafe",
                "r3f_mix_example",
                "r3f_mix_noncomp",
                "r3f_mix_macro",
                "r3f_mix_macro_std",
                "r3f_mix_univ",
            ]),
        ),
        // Part 3g (rule R-3g-1). `nonrec` in a block of two or more definitions is not asked
        // (the form before the part): `r3g_mix_nonrec` is KNOWN with the token Lean does not
        // have; `r3g_nonrec_certain` becomes the gap of rule R-3f-1 (another sentence).
        (
            FrontendFault::MutualNonrecNotAsked,
            strs(&["r3g_mix_nonrec", "r3g_nonrec_certain"]),
        ),
        // Part 3e (rule R-3e-2, entry S4w-47). The members of an element are not asked.
        (
            FrontendFault::MutualDoubtConstantsOnly,
            strs(&["r3e_member_earlier", "r3f_ctor_certain"]),
        ),
        // Part 3e (item A2). The expander keeps the start's template of a kind that has no
        // entry at the moment: the token `zzold` enters.
        (
            FrontendFault::ExpanderStartTemplateKept,
            strs(&["r3e_start_gone"]),
        ),
        // ==== PART 3e faults: end
        // The variables by the text of the outer command: what a macro makes is not seen.
        (
            FrontendFault::SectionVarsOuterOnly,
            strs(&[
                "w11_macvar",
                "w11_macsec",
                "w11_macns",
                "w11_macend",
                "w11_macvardef",
                "w11_macvar (opt-in)",
                "w11_macsec (opt-in)",
                "w11_macvar = w11_wrvar",
                "w11_macsec = w11_wrsec",
                VAR_IMPORTER,
            ]),
        ),
        // A scope that ends keeps its variables: after the macro-made `end`, and after the
        // `end` of the macro-made `section` of the control, the variable is still taken.
        (
            FrontendFault::SectionVarsPushNoPop,
            strs(&["w11_macend", "w11_macsec_ctl"]),
        ),
    ] {
        for (label, d) in differences(&|s| Frontend::new(layered(s)).with_fault(fault)) {
            if d.is_empty() == caught.contains(&label) {
                wrong.push(format!("{fault:?} on {label}: {d:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The regeneration: real Lean builds the two modules and answers every file again with the
/// recorded output.
#[test]
fn parts_fixtures_regenerate() {
    let Some(lean) = std::env::var_os(common::ENV_LEAN_BIN).filter(|l| !l.is_empty()) else {
        eprintln!("skipped: {} is not set", common::ENV_LEAN_BIN);
        return;
    };
    let ids: Vec<&str> = ROWS
        .iter()
        .map(|(id, _, _)| *id)
        .chain([VAR_IMPORTER, OPEN_IMPORTER, EXPORT_WRITTEN])
        .collect();
    let modules = [VAR_MODULE, (OPEN_MODULE, OPEN_MODULE)];
    plain_support::regenerate(&lean, "w11-s4w-parts", &modules, &ids);
}
