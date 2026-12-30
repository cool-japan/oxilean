//! **Rule E's reading of the door table** (step S4i, S-U2 integration and S-U3 of the W11
//! user-code decision): which toolchain syntax kinds make Lean evaluate code taken from the
//! command (RunAt), and which applications of an attribute are registrations of user code
//! (InForce, cases 2 to 5 of the decision's D3.2).
//!
//! The table is [`crate::grammar::embedded::DOORS`] (`data/doors.tsv`), computed from the
//! compiled IR of the pinned toolchain by `tools/lean-grammar-dump` (`grammardump doors`,
//! `--reg-search bounded`; door round six, merged by step S4k). It is **PROVISIONAL**: it rests
//! on the premises its report names (`PREMISE` lines; the crate README lists them with what
//! would remove each): P1 (compiled code of a constant outside the toolchain runs only through
//! an evaluation primitive), REG-BOUND (registries and their writers found by the bounded
//! search), ATTRNOT (an `N` attribute row only from a hand row that read the registration, in
//! the single form `attrnot:<source>`), ATTREDGE, K1, K3, QPD, the closing properties, STRCAT,
//! SUMMARY, PP and KL.
//!
//! What this module answers, each from Lean's source at the pinned version (Lean
//! v4.37.0-rc1, `src/lean/`):
//! - [`attribute_name`]: the name `elabAttr` gives an attribute node
//!   (`Lean/Elab/Attributes.lean:51-62`).
//! - [`attribute_verdict`]: whether applying (or erasing) that attribute registers user code:
//!   a name that is no toolchain attribute (a user attribute, or a name that resolves to
//!   nothing: decision D3.3), an `R` row whatever its fourth column says (`undecided` is the
//!   table's safe default, not knowledge), an `R-if-simproc` row on a simproc declaration or a
//!   constant the caller cannot tell; never an `N` row.
//! - [`door_kind_in`]: the first node of a tree whose kind has a `kind … C` row, with the two
//!   rows that are not plain: `Lean.Parser.Tactic.decide` is a door only when its
//!   configuration may select `native` ([`decide_may_run_native`]), and
//!   `Lean.Parser.Command.versoCommentBody` is a door on the node (the port's parser builds that
//!   node where Lean's does: `doc.verso` / `doc.verso.module`, `src/native/comment/`). The
//!   content of a quotation is data at its command, not a door. The row of
//!   `Lean.Parser.Term.dynamicQuot` carries the condition `quot-parser-decl`: it is never a door
//!   by its kind name; the driver tests it at the parse of the command
//!   ([`quot_parser_decl_door`], step S4k).
//!
//! **The `deriving` command and clause (step S4s, entry 0)** are decided by a rule of the text,
//! not by a caller's measured kind list nor by a list of the classes the toolchain has handlers
//! for. Lean's source at the pinned version:
//! - `registerDerivingHandler` (`Lean/Elab/Deriving/Basic.lean:282-288`) throws unless
//!   `initializing`: a handler enters `derivingHandlersRef` only while a module's initializers
//!   run, so a handler of user code comes from an initializer of an import (the `Initializer`
//!   entry of rule E, in force from the importer's header) or from code that rule E already
//!   counts where it runs (a door such as `#eval` writing the reference, a user elaborator).
//!   The initializers of the file itself do not run while it is elaborated.
//! - `applyDerivingHandlers` (`:290-309`) runs the handlers registered for the class, or throws
//!   "No deriving handlers have been implemented for class" and runs nothing (real Lean on
//!   `drv_no_handler`).
//! - `elabDeriving` (`:358-385`, the command `Lean.Parser.Command.deriving`): when a named
//!   declaration is a definition, the delta deriving `elabDefDeriving` (`:340-357`) and
//!   `processDefDeriving` (`:178-268`): the class term is elaborated, the instance is found by
//!   instance synthesis (`mkInst`), declared (`addDecl` / `addAndCompile`) and registered
//!   (`registerInstance`, `addInstance` at the default priority); no handler runs. Otherwise
//!   `DerivingClassView.applyHandlers` (`:327-333`) for each class in order, the first error
//!   ending the command (the later classes make nothing).
//! - The clause of a `def` (`Lean/Elab/MutualDef.lean:1456-1472`, `processDeriving`): the delta
//!   deriving, each class under `withLogging` (real Lean on `drv_def_tostring`, Cli's form
//!   `def ModuleName := Lean.Name deriving …, ToString`: the instance is found). The clause of
//!   `inductive`, `structure` and `class` (`Lean/Elab/MutualInductive.lean:1654-1680`,
//!   `applyDerivingHandlers` at the start of the postprocessing): the handlers, the first error
//!   ending the postprocessing (the docstrings and the `afterCompilation` attributes after it are
//!   not applied; on a type declaration the port applies no attribute effect of its own: a
//!   parser attribute on a `structure` changes nothing in either, on an `inductive` it is the
//!   gap `CommandNotImplemented`, and a registration of user code is rule E's entry, the wide
//!   side).
//!
//! So in a state the port calls known (no user code in force or run before), every handler
//! that runs is one the toolchain registers in a `builtin_initialize`, and a deriving runs no
//! code from outside the toolchain that rule E does not already count: a clause is no entry of
//! rule E whatever its class, and the command is no door ([`crate::frontend::decisions`], the
//! `Deriving` decision). Under the opt-in Assumed, a handler of an assumed initializer runs
//! within the assumption (`use_attr` stays the header gap of `Uc.M` without it). What the
//! toolchain's handlers and the delta deriving make is declarations only (step S4n read every
//! handler: `Lean/Elab/Deriving/{BEq,DecEq,FromToJson,Hashable,Inhabited,LawfulBEq,Nonempty,Ord,
//! ReflBEq,Repr,SizeOf,ToExpr,TypeName}.lean`, `Lean/Server/Rpc/Deriving.lean`): their
//! commands are elaborated under the rules in force (the E4 check of the plain context: a
//! foreign rule of any category is the gap), and the instances among them are read by the
//! crate-private module `frontend::instances` (an instance of each class for each type, the
//! `RpcEncodable` handler's packet type with its `FromJson` / `ToJson` and `SizeOf` instances;
//! every instance Lean does not make after an error counts too: the wide side). The NAMES of
//! what they declare (`mkInstName`, `Lean/Elab/Deriving/Util.lean:103-109`, the auxiliary
//! functions `instReprS.repr` of `:116-122` and the namespace `instReprS` they register,
//! `mkInstanceNameOfType` of the delta deriving, `Lean/Elab/DeclNameGen.lean:291-304`) are not
//! entered, as for every `instance` without a name. Real Lean settled the two inputs (finding
//! A-F1 / A-F2 of the check of S4s): `syntax (name := instReprS) …` after `deriving Repr` is
//! refused as already declared (no token), `open instReprS N` opens `N`. Since steps S4t and
//! S4v a conclusion from the absence of such a name or namespace AT THE SITES UNDER THE RULE
//! is the named gap `GeneratedNameInDoubt` ([`crate::env::generated`]: the inventory, the list
//! of the sites under the rule and of those not under it yet, and the rule; fixtures
//! `pl_gen_*`); what stays is the wide side (the names are not computed yet) and the sites
//! that module lists as not under the rule. The
//! hygienic names (the `RpcEncodable` packet type) cannot be written. Every known state also
//! assumes no `--plugin` / `--load-dynlib` of user code (a plugin's `builtin_initialize` runs
//! at start-up and can register a deriving handler the text does not show).

use crate::frontend::summary::UserCodeEntry;
use crate::name::Name;
use crate::parser::OpenDecl;
use crate::syntax::lit::is_lit;
use crate::syntax::Syntax;
use std::collections::HashMap;
use std::sync::OnceLock;

mod rule_attrs;
mod shapes;
#[cfg(feature = "instrument-faults")]
pub(crate) use shapes::planted;
pub(crate) use shapes::{config_item_form, has_opening_pattern, is_data, ConfigForm};

/// The class of a toolchain attribute in the door table (`attr <A> <class> <how>`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum AttrClass {
    /// `R`: its `add`, `erase` or import evaluates the tagged constant; `undecided` when the
    /// table could not decide and took the safe default.
    Runs {
        /// The fourth column is `undecided`.
        undecided: bool,
    },
    /// `R-if-simproc`: it evaluates the tagged constant when that constant is a simproc
    /// declaration (`getSimprocFromDecl`, `Lean/Meta/Tactic/Simp/Simproc.lean:123-139`).
    RunsIfSimproc,
    /// `N`: it evaluates nothing the user wrote; the reason the table gives.
    NotRegistration(String),
}

/// The condition of a `kind … C` row (its fifth column).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum KindCondition {
    /// Unconditional on the node.
    Always,
    /// `optconfig-native`: only when the node's configuration may select `native`.
    OptConfigNative,
    /// `quot-parser-decl`: a `Lean.Parser.Term.dynamicQuot` node of parsed text whose
    /// identifier resolves to exactly one parser-typed declaration outside the toolchain
    /// (`Lean/Parser/Extension.lean:794-864`, read at the parse of the command that holds it).
    QuotParserDecl,
}

/// The door table, read once from the embedded data.
#[derive(Debug, Default)]
pub(crate) struct DoorTable {
    /// `kind <K> C <site> [condition]`.
    pub(crate) kinds: HashMap<Name, KindCondition>,
    /// `attr <A> <class> <how>`.
    pub(crate) attrs: HashMap<Name, AttrClass>,
    /// `reg <F> <field> <time>`: the registration functions with their fields and run times.
    pub(crate) regs: Vec<(Name, String, String)>,
    /// `site <S> R <form> <times>`: the evaluation sites with the declaration form that feeds
    /// them (`decl:<form>`, `attr:<a>`, `code:<ext>`, `toolchain`, `init`).
    pub(crate) sites: Vec<(Name, String, String)>,
    /// Lines the reader did not understand (the always-on test requires none).
    pub(crate) malformed: Vec<String>,
}

/// A name of the table: Lean's display form where it parses (escapes, numeric components),
/// else the text as one component (attribute names such as `lia!?`).
fn table_name(text: &str) -> Name {
    Name::from_display(text).unwrap_or_else(|_| Name::mk_simple(text))
}

impl DoorTable {
    /// Reads the table's text (tab-separated, one row per line).
    pub(crate) fn parse(text: &str) -> DoorTable {
        let mut table = DoorTable::default();
        for line in text.lines().filter(|l| !l.is_empty()) {
            let cols: Vec<&str> = line.split('\t').collect();
            match cols.as_slice() {
                ["kind", k, "C", _site] => {
                    table.kinds.insert(table_name(k), KindCondition::Always);
                }
                ["kind", k, "C", _site, "optconfig-native"] => {
                    table
                        .kinds
                        .insert(table_name(k), KindCondition::OptConfigNative);
                }
                ["kind", k, "C", _site, "quot-parser-decl"] => {
                    table
                        .kinds
                        .insert(table_name(k), KindCondition::QuotParserDecl);
                }
                ["attr", a, "R", how] => {
                    table.attrs.insert(
                        table_name(a),
                        AttrClass::Runs {
                            undecided: *how == "undecided",
                        },
                    );
                }
                ["attr", a, "R-if-simproc", _how] => {
                    table.attrs.insert(table_name(a), AttrClass::RunsIfSimproc);
                }
                // `attrnot:<source>` is the only form of an N row (door round six, part three: an
                // attribute is N only through a hand row that cites the registration's source).
                // A row of another form (`data-fed:`, `no-site-reachable:` of earlier rounds) is
                // refused: it is not read, so the attribute counts as no toolchain attribute (a
                // registration), and it is listed as malformed.
                ["attr", a, "N", how] if how.starts_with("attrnot:") => {
                    table
                        .attrs
                        .insert(table_name(a), AttrClass::NotRegistration((*how).to_owned()));
                }
                ["reg", f, field, time] => {
                    table
                        .regs
                        .push((table_name(f), (*field).to_owned(), (*time).to_owned()));
                }
                ["site", s, "R", form, times] => {
                    table
                        .sites
                        .push((table_name(s), (*form).to_owned(), (*times).to_owned()));
                }
                _ => table.malformed.push(line.to_owned()),
            }
        }
        table
    }
}

/// The door table of the shipped data ([`crate::grammar::embedded::DOORS`]).
pub(crate) fn door_table() -> &'static DoorTable {
    static CELL: OnceLock<DoorTable> = OnceLock::new();
    CELL.get_or_init(|| DoorTable::parse(crate::grammar::embedded::DOORS))
}

/// The name `elabAttr` gives an attribute node (`attrInstance[1]`,
/// `Lean/Elab/Attributes.lean:57-62`): the identifier of a `Lean.Parser.Attr.simple` node with
/// its macro scopes erased, else the last component of the node's kind; `None` where Lean
/// throws "Unknown attribute" (a kind whose last component is not a string). Lean expands the
/// attribute's macros first (`expandMacros attr`, line 56); the port does not expand them: this
/// name is Lean's only where no macro rule is in force for the node's kind, which
/// [`attribute_as_elaborated`] checks first (step S4l, finding A5: the earlier sentence claimed
/// the caller passes the expanded node, which no caller did).
pub(crate) fn attribute_name(attr: &Syntax) -> Option<Name> {
    if attr.is_of_kind(&Name::from_parts(&["Lean", "Parser", "Attr", "simple"])) {
        return Some(attr.get_arg(0).get_id().erase_macro_scopes());
    }
    match attr {
        Syntax::Node(_) => attr.get_kind().last_str().map(Name::mk_simple),
        _ => None,
    }
}

/// Why applying or erasing an attribute registers user code (InForce, case 2 of D3.2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum AttrRegistration {
    /// No toolchain attribute has this name: a user attribute, or a name that resolves to
    /// nothing (D3.3: an attribute that cannot be resolved counts as a registration).
    NotToolchain,
    /// An `R` row (`undecided` included: the table's safe default).
    Runs {
        /// The row's fourth column is `undecided`.
        undecided: bool,
    },
    /// An `R-if-simproc` row on a simproc declaration, or on a constant the caller cannot tell.
    RunsOnSimproc,
}

/// Whether applying (or erasing) the attribute `name` to a constant registers user code.
/// `simproc` says whether the tagged constant is a simproc declaration of the file or of the
/// import closure (`simproc_decl`, `simproc`, `dsimproc`, `dsimproc_decl`); `None` when the
/// caller cannot tell, which counts as a registration for an `R-if-simproc` row. `None` for an
/// `N` row: the attribute evaluates nothing the user wrote.
pub(crate) fn attribute_verdict(name: &Name, simproc: Option<bool>) -> Option<AttrRegistration> {
    match door_table().attrs.get(name) {
        None => Some(AttrRegistration::NotToolchain),
        Some(AttrClass::Runs { undecided }) => Some(AttrRegistration::Runs {
            undecided: *undecided,
        }),
        Some(AttrClass::RunsIfSimproc) => {
            (simproc != Some(false)).then_some(AttrRegistration::RunsOnSimproc)
        }
        Some(AttrClass::NotRegistration(_)) => None,
    }
}

/// Whether a `decide` node's configuration may select `native` (the row
/// `kind Lean.Parser.Tactic.decide C … optconfig-native`; `Lean.Meta.nativeEqTrue`,
/// `Lean/Meta/Native.lean:37-67`). Not a door only when the node's `optConfig`
/// (`Init/Tactics.lean:16-31`) has no item, or every item is `+n`, `-n` or `(n := v)` with `n`
/// a name other than `native` (and other than `config`, whose value is a whole configuration),
/// or is `-native` or `(native := false)`, read by the item's atoms ([`config_item_form`]). Item names are compared as names: the identifier's
/// value (escapes removed: `+«native»` is `native`), macro scopes erased; a dotted name is not
/// read. As values only the identifiers `true` and `false` are read (`evalBoolStx`,
/// `Lean/Elab/ConfigEval/Instances.lean:30-41`); Lean also reads `Bool.true` and `.true`,
/// which this test takes as a door: an over-approximation. An antiquotation, an item of
/// another shape, anything the test cannot read is a door.
pub(crate) fn decide_may_run_native(decide: &Syntax) -> bool {
    let native = Name::mk_simple("native");
    let config = Name::mk_simple("config");
    let mut items = Vec::new();
    for arg in decide.get_args().iter().skip(1) {
        if !collect_config_items(arg, &mut items) {
            return true;
        }
    }
    items.iter().any(|item| {
        let id_stx = item.get_arg(1);
        if !id_stx.is_ident() {
            return true;
        }
        let id = id_stx.get_id().erase_macro_scopes();
        if id.components().len() != 1 || id == config {
            return true;
        }
        match config_item_form(item) {
            Some(ConfigForm::On) => id == native,
            Some(ConfigForm::Off) => false,
            Some(ConfigForm::Value) => {
                if id != native {
                    return false;
                }
                let value = item.get_arg(3);
                !(value.is_ident()
                    && value.get_id().erase_macro_scopes() == Name::mk_simple("false"))
            }
            None => true,
        }
    })
}

/// The configuration items under `stx` (`optConfig`, its null node, `configItem`); `false` when
/// it holds anything else (an antiquotation, a node of another kind).
fn collect_config_items<'a>(stx: &'a Syntax, out: &mut Vec<&'a Syntax>) -> bool {
    match stx {
        Syntax::Node(_) => {
            if stx.is_any_antiquot() || stx.is_antiquots() {
                return false;
            }
            match stx.get_kind().last_str() {
                Some("posConfigItem" | "negConfigItem" | "valConfigItem") => {
                    out.push(stx);
                    true
                }
                Some("optConfig" | "configItem" | "null") => {
                    stx.get_args().iter().all(|a| collect_config_items(a, out))
                }
                _ if stx.get_kind().is_anonymous() => {
                    stx.get_args().iter().all(|a| collect_config_items(a, out))
                }
                _ => false,
            }
        }
        Syntax::Missing => true,
        Syntax::Atom(_) | Syntax::Ident(_) => false,
    }
}

/// The first node of `stx` (pre-order) whose kind is a door of the table: a `kind … C` row,
/// `decide` only when [`decide_may_run_native`]. The content of a quotation is data at this
/// command and is not searched, but for the terms of its antiquotations
/// ([`Syntax::antiquotation_terms`]); the quotation node's own kind is.
pub(crate) fn door_kind_in(stx: &Syntax) -> Option<Name> {
    door_kind_with(stx, door_table(), false)
}

/// `template`: the tree is one a rule makes, and a use of what it makes can elaborate the term of
/// an escaped antiquotation.
fn door_kind_with(stx: &Syntax, table: &DoorTable, template: bool) -> Option<Name> {
    let Syntax::Node(_) = stx else {
        return None;
    };
    if let Some(k) = door_kind_with_own(stx, table) {
        return Some(k);
    }
    if is_data(stx) {
        return code_in_data(stx, template)
            .into_iter()
            .find_map(|a| door_kind_with(a, table, template));
    }
    stx.get_args()
        .iter()
        .find_map(|a| door_kind_with(a, table, template))
}

/// The terms of the quotation `stx` that are no data (S4w-65).
fn code_in_data(stx: &Syntax, template: bool) -> Vec<&Syntax> {
    #[cfg(feature = "instrument-faults")]
    if planted::is(planted::Fault::AntiquotationTermsAsData) {
        return Vec::new();
    }
    stx.antiquotation_terms(template)
}

/// The first door in the **right side** of a template rule (finding K1/K2 of the door rounds,
/// `frozen-r4/p2.lean` cases G and T): the content of every quotation under `rhs` is searched
/// as a tree Lean will elaborate wherever the rule fires, with [`door_kind_in`]'s rows and
/// `decide`'s test (an antiquotation in its configuration is a door). A rule whose right side
/// holds a door is code in force from its command on, in the file and in importers: the
/// toolchain builds syntax of extensible kinds that no tree shows (`get_elem_tactic` for
/// `a[i]`, `decreasing_tactic`, `trivial`), so the rule can fire at a command whose own tree
/// holds no door. A rule with a door on its own right side is in force by itself; no closure
/// over the other rules is needed, because each rule is judged by itself, at its own command, by
/// what its right side makes: a door here; an attribute that is written on a declaration or a
/// `let rec` of the right side ([`rhs_marker`]); the attribute the rule itself makes
/// ([`rule_attrs::attribute_made`]). So a rule without an entry expands only to syntax whose
/// doors and attributes come from the command's tree (searched by RunAt and by the walk) or from
/// another rule that has its own entry, or none. That sentence was wrong for attributes until fix
/// turn 7 of package 9: a rule that turned a harmless attribute into `macro` had no entry, and
/// the attribute it was used on had been asked before the rule was in force (real Lean: the
/// fixtures `t7_s1` to `t7_s3`). (A macro written as Lean code is user code in force by its
/// attribute, [`attribute_entry`]: its body is not asked for doors.)
pub(crate) fn rule_rhs_door(rhs: &Syntax) -> Option<Name> {
    rhs_door_with(rhs, door_table())
}

/// A door anywhere in `stx`, the outermost quotations transparent (their content is the
/// template); quotations nested in a template stay data, but for the terms of all their
/// antiquotations: the use of the rule, or of what it makes, elaborates them.
fn rhs_door_with(stx: &Syntax, table: &DoorTable) -> Option<Name> {
    let Syntax::Node(_) = stx else {
        return None;
    };
    if let Some(k) = door_kind_with_own(stx, table) {
        return Some(k);
    }
    if is_data(stx) {
        return stx
            .get_args()
            .iter()
            .find_map(|a| door_kind_with(a, table, true));
    }
    stx.get_args().iter().find_map(|a| rhs_door_with(a, table))
}

/// A command kind that is an in-force marker by itself (`elab`, `elab_rules`, the simproc
/// commands), for a node of a right side ([`rhs_marker`]).
fn marker_command(kind: &Name) -> bool {
    *kind == Name::from_parts(&["Lean", "Parser", "Command", "elab"])
        || *kind == Name::from_parts(&["Lean", "Parser", "Command", "elab_rules"])
        || is_simproc_command(kind)
}

/// `attribute [...] ids`: the marker walk reads its instances with its constants.
const ATTRIBUTE_COMMAND: [&str; 4] = ["Lean", "Parser", "Command", "attribute"];
/// An attribute instance (of a declaration's modifiers, of a `let rec`).
const ATTR_INSTANCE: [&str; 4] = ["Lean", "Parser", "Term", "attrInstance"];
/// A binder's `by` default.
const BINDER_TACTIC: [&str; 4] = ["Lean", "Parser", "Term", "binderTactic"];
/// The right sides of a rule-defining command: every alternative of `macro_rules`
/// (`matchAlt`: `"|" patterns "=>" rhs`, the right side at index 3), the last argument of
/// `macro`, `notation` and the mixfix commands (their template). `None` for another command.
pub(crate) fn rule_right_sides(cmd: &Syntax) -> Option<Vec<&Syntax>> {
    let kind = cmd.get_kind();
    match kind.last_str() {
        Some("macro_rules") => {
            let alt = Name::from_parts(&["Lean", "Parser", "Term", "matchAlt"]);
            Some(
                cmd.top_down(false)
                    .filter(|n| n.is_of_kind(&alt))
                    .map(|n| n.get_arg(3))
                    .collect(),
            )
        }
        // `macro … macroTail`, `macroTail := ":" ident "=>" macroRhs` (`Lean/Parser/Command.lean`).
        Some("macro") => cmd.get_args().last().map(|tail| {
            if tail.is_of_kind(&Name::from_parts(&[
                "Lean",
                "Parser",
                "Command",
                "macroTail",
            ])) {
                vec![tail.get_args().last().unwrap_or(tail)]
            } else {
                vec![tail]
            }
        }),
        Some("notation" | "mixfix") => cmd.get_args().last().map(|r| vec![r]),
        // `binder_predicate … => rhs` (`Lean/Elab/BinderPredicates.lean:16-31`): `elabBinderPred`
        // elaborates `macro_rules | `(satisfies_binder_pred% $x $pat) => $rhs`, so the last
        // argument is the right side of a `macro_rules` alternative (step S4l, finding R2A-F1).
        Some("binderPredicate") => cmd.get_args().last().map(|r| vec![r]),
        _ => None,
    }
}

/// The node's own kind as a door, without its children.
fn door_kind_with_own(stx: &Syntax, table: &DoorTable) -> Option<Name> {
    let kind = stx.get_kind();
    match table.kinds.get(&kind) {
        Some(KindCondition::Always) => Some(kind),
        Some(KindCondition::OptConfigNative) if decide_may_run_native(stx) => Some(kind),
        // never C by its kind name: the driver tests the condition at the parse of the command
        // ([`quot_parser_decl_door`]); a node an expansion or a template produced is not parsed
        // text, and Lean evaluates nothing for it (`parserOfStackFn` runs only in the parser)
        Some(KindCondition::QuotParserDecl) => None,
        _ => None,
    }
}

/// Whether a door kind of the table (a `kind … C` row, the `decide` row included: a tactic kind
/// recorded without its node cannot show its configuration) has the name `kind`.
pub(crate) fn is_door_kind(kind: &Name) -> bool {
    !matches!(
        door_table().kinds.get(kind),
        None | Some(KindCondition::QuotParserDecl)
    )
}

/// The kinds whose row carries the condition `quot-parser-decl` (`Lean.Parser.Term.dynamicQuot`).
pub(crate) fn quot_parser_decl_kinds() -> Vec<Name> {
    let mut kinds: Vec<Name> = door_table()
        .kinds
        .iter()
        .filter(|(_, c)| **c == KindCondition::QuotParserDecl)
        .map(|(k, _)| k.clone())
        .collect();
    kinds.sort();
    kinds
}

/// **The condition `quot-parser-decl`** of the door table (step S4k; the row
/// `kind Lean.Parser.Term.dynamicQuot C Lean.Parser.parserOfStackFn quot-parser-decl`, the
/// legend of door round six with checker finding C6-4): Lean evaluates a constant for a dynamic
/// quotation only in `parserOfStackFn` (`Lean/Parser/Extension.lean:836-864`), while it parses
/// the command that holds the quotation, and only when `resolveParserNameCore` (:794-825, with
/// `unsetExporting`: private names visible) gives exactly one candidate that is a parser
/// constant: (a) a pre-resolved `.decl n []` of a parser type (macro syntax only); (b) a
/// syntax category of the name is a category, not a constant; (c) `resolveGlobalName` as it is
/// (the first namespace level with any match, export aliases and private names included), then
/// only the entries `(name, [])` whose declared type is syntactically `Parser`,
/// `TrailingParser`, `ParserDescr` or `TrailingParserDescr`; (d) else a parser alias. Two or
/// more candidates, or none and no alias, are Lean's parse errors ("ambiguous parser name",
/// "unknown parser"), which the engine gives as Lean does ([`crate::engine::stack_parser`]):
/// nothing is evaluated.
///
/// The port's parser runs the same resolution ([`crate::env::StateEnv`]'s
/// `resolve_parser_name`, the declarations of the file and of the import closure, the context
/// of the parse with its `open … in` scopes) and reports every constant it evaluates there
/// ([`crate::parser::ParserEnv::note_parser_of_stack_eval`]). This function judges those
/// reports. A constant of the toolchain is not a door. A description (`ParserDescr`,
/// `TrailingParserDescr`) outside the toolchain is a value the port evaluates from the text,
/// which the gate `TextEvaluationDiffers` covers (audit `audit-cost/REPORT.md` (d)), but Lean
/// compiles it with `compileParserDescr`, whose `ParserDescr.parser n` evaluates the compiled
/// constant `n` (`mkParserOfConstantAux`, `Lean/Parser/Extension.lean:268-313`): so a
/// description is a door when what its value read (`descr_deps`: the constants the command
/// that declared it looked up, and theirs, step S4h) holds a compiled parser outside the
/// toolchain (`compiled_user_parser`: a `Parser` / `TrailingParser` constant of the file or of
/// a module outside the toolchain), and when the port does not have that record (`None`: where
/// the port cannot decide, the answer is C). Any other constant (a compiled parser outside the
/// toolchain, or one the constant table does not have) is the door. The result names the
/// constant Lean runs: the compiled parser a description reached, or the constant itself.
/// `toolchain` tells a toolchain module.
pub(crate) fn quot_parser_decl_door(
    evals: &[crate::env::StackEval],
    toolchain: &dyn Fn(&Name) -> bool,
    descr_deps: &dyn Fn(&Name) -> Option<std::sync::Arc<[Name]>>,
    compiled_user_parser: &dyn Fn(&Name) -> bool,
) -> Option<Name> {
    for e in evals {
        // A constant of the toolchain: the table has every parser constant of the toolchain
        // (the grammar data), so one it has is no door and one it lacks is no parser.
        if e.module.as_ref().is_some_and(toolchain) {
            continue;
        }
        if !(e.known && e.is_descr) {
            return Some(e.decl_name.clone());
        }
        match descr_deps(&e.decl_name) {
            None => return Some(e.decl_name.clone()),
            Some(deps) => {
                if let Some(d) = deps.iter().find(|d| compiled_user_parser(d)) {
                    return Some(d.clone());
                }
            }
        }
    }
    None
}

/// The first node of `stx` (pre-order, quotations searched too: the node is parsed text) whose
/// kind carries the condition `quot-parser-decl`: the conservative reading of a command whose
/// parse was not observed ([`crate::frontend::Frontend::effect`] on a tree parsed elsewhere):
/// every such node counts as C.
pub(crate) fn quot_kind_in(stx: &Syntax) -> Option<Name> {
    let kinds = quot_parser_decl_kinds();
    stx.top_down(false)
        .map(|n| n.get_kind())
        .find(|k| kinds.contains(k))
}

/// What [`registrations`] needs from the driver.
#[derive(Clone, Copy)]
pub(crate) struct RegistrationContext<'a> {
    /// The module of the file.
    pub(crate) module: &'a Name,
    /// The current namespace.
    pub(crate) namespace: &'a Name,
    /// The open declarations in force.
    pub(crate) open_decls: &'a [OpenDecl],
    /// `resolveGlobalConstNoOverload` in the command's scope ([`crate::env::ident`]).
    pub(crate) resolve: &'a dyn Fn(&Syntax) -> Option<Name>,
    /// Whether a constant is a simproc declaration of the file or of the closure (`None`: not
    /// known).
    pub(crate) is_simproc: &'a dyn Fn(&Name) -> Option<bool>,
    /// Whether an attribute is the parser attribute `<cat>_parser` of a category in force:
    /// the constant it registers is evaluated by the port from its text (`decl:parserDescr`
    /// of the door table: step S4h's text evaluation, exempt under D3.2 unless a hatch is in
    /// force, which is the gap `TextEvaluationDiffers`).
    pub(crate) is_parser_attribute: &'a dyn Fn(&Name) -> bool,
    /// For a `macro` command: whether the port runs its right side itself (D3.2: "command macros
    /// whose bodies the port interprets in full" are exempt): `Some(true)` when
    /// [`crate::command::cmd_macro::CommandMacro::of_macro_in`] accepts it as a template whose
    /// antiquotation terms are pattern variables or terms of the closed set of
    /// `command::macro_eval` (`mkIdent`, `quote`, `++`, `.getId`, literals: toolchain functions
    /// the port evaluates as Lean computes them), or when Lean adds no rule for it (an unknown
    /// identifier: "Unknown identifier", no `macro_rules`); `Some(false)` when the right side is
    /// not a quotation or a term is outside the set (Lean code); `None` for every other command
    /// (then [`is_template`] decides).
    pub(crate) macro_template: Option<bool>,
    /// The planted fault `TemplateExemptionTooWide`.
    pub(crate) code_as_template: bool,
    /// The planted fault `TemplateWithDoorExempt`.
    pub(crate) door_templates_exempt: bool,
    /// Whether a macro rule of the file or of an import may be in force for an attribute
    /// node's kind (step S4l, entry 1; [`attribute_as_elaborated`]).
    pub(crate) attr_macro_in_force: &'a dyn Fn(&Name) -> bool,
    /// The planted fault `RhsMarkersIgnored` (step S4l, entry 5 (b)).
    pub(crate) rhs_markers_ignored: bool,
    /// Whether a kind is one of the category `attr`: the declaration of a parser of that
    /// category, active or scoped in a namespace that is not active ([`rule_attrs`]).
    pub(crate) is_attr_kind: &'a dyn Fn(&Name) -> bool,
    /// `isValidSyntaxNodeKind`, the kinds of scoped parsers that are not active included, and
    /// which names are in doubt.
    pub(crate) is_kind: &'a crate::frontend::rules::KindTest<'a>,
}

/// **The attribute as `elabAttr` elaborates it** (step S4l, entry 1; findings A1, B-F1, A5 of
/// the review of S4i to S4k). `elabAttr` (`Lean/Elab/Attributes.lean:51-62`) runs
/// `liftMacroM <| expandMacros attr` (line 56) BEFORE it takes the name: `expandMacros`
/// (`Lean/Elab/Util.lean`, `expandMacroImpl?` on the node, the macros of its kind newest
/// first, the next one on `unsupportedSyntax`, again on the result until no macro applies)
/// may turn the node into another attribute, so the name read from the node as parsed is the
/// name Lean applies only when no macro rule is in force for the node's kind. The port does not
/// expand an attribute node: a node whose kind has a macro rule of the file or of an import in
/// force (any rule: a template, code, a rule of an import whose summary does not record its
/// rules) is [`AttrElaborated::MacroInForce`], a registration of user code named by the kind
/// (the rule may produce any attribute, `command_elab` or a user attribute among them; real
/// Lean on `p1_attr_hijack` and `attr_macro2` of the review). Otherwise the name is
/// [`attribute_name`]'s. NOT DONE (named): the narrowing that expands a template rule as Lean
/// does and names the result; until then every attribute behind a rule in force is the
/// registration (the wide side), also for a rule whose expansion is an `N` attribute.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum AttrElaborated {
    /// No rule in force: the name Lean takes (`None`: Lean's "Unknown attribute").
    Named(Option<Name>),
    /// A macro rule may expand the node: the node's kind.
    MacroInForce(Name),
}

/// [`AttrElaborated`] of the attribute node `attr` (`attrInstance[1]`).
pub(crate) fn attribute_as_elaborated(
    attr: &Syntax,
    macro_in_force: &dyn Fn(&Name) -> bool,
) -> AttrElaborated {
    let kind = attr.get_kind();
    if macro_in_force(&kind) {
        return AttrElaborated::MacroInForce(kind);
    }
    AttrElaborated::Named(attribute_name(attr))
}

/// What a command registers of user code (InForce, cases 2, 3 and 5 of rule E and the
/// declaration forms of the `site` rows), and what it records for the summary.
#[derive(Debug, Default)]
pub(crate) struct Registrations {
    /// The entries, first by position.
    pub(crate) entries: Vec<UserCodeEntry>,
    /// The simproc declarations the command declares.
    pub(crate) simprocs: Vec<Name>,
    /// Whether it makes a declaration a simproc that `simprocs` does not name (step S4w, part B,
    /// entry S4w-81): then of no constant it is known that it is none.
    pub(crate) simproc_unknown: bool,
    /// The node kinds of the `by` defaults of its binders and fields (`binderTactic`).
    pub(crate) auto_tactic_kinds: Vec<Name>,
    /// Whether an entry says already that the command writes the word `autoParam`.
    auto_param: bool,
}

fn kind_is(stx: &Syntax, parts: &[&str]) -> bool {
    stx.is_of_kind(&Name::from_parts(parts))
}

/// The simproc declaring commands of the toolchain (`simproc`, `simproc_decl`, `dsimproc`,
/// `dsimproc_decl`, their `cbv` and `builtin_` forms: the notation commands of
/// `Init/Simproc.lean` and `Init/Cbv.lean`), and the commands whose elaborators register a
/// declaration of the file as a simproc (step S4l, entry 4; finding B-F2): `simproc_pattern%`
/// (`Lean/Elab/Tactic/Simproc.lean:40-46`, `registerSimproc`), `cbv_simproc_pattern%`
/// (`Lean/Elab/Tactic/CbvSimproc.lean`, `registerCbvSimproc`, line 60) and their `builtin_`
/// forms (`declareBuiltin`: run only in a binary, the wide side). Every kind of
/// `data/core.cmdkinds.jsonl` whose macro is of `Init.Simproc` / `Init.CbvSimproc` or whose
/// elaborator is of `Lean.Elab.Tactic.Simproc` / `Lean.Elab.Tactic.CbvSimproc` (the modules of
/// `registerSimproc`'s and `registerCbvSimproc`'s callers; the unit test derives the set from
/// the data).
const SIMPROC_COMMANDS: [&str; 16] = [
    "Lean.Parser.simprocPattern",
    "Lean.Parser.simprocPatternBuiltin",
    "Lean.Parser.cbvSimprocPattern",
    "Lean.Parser.cbvSimprocPatternBuiltin",
    "Lean.Parser.«command_Builtin_cbv_simproc_decl_(_):=_»",
    "Lean.Parser.«command_Builtin_dsimproc_decl_(_):=_»",
    "Lean.Parser.«command_Builtin_simproc_decl_(_):=_»",
    "Lean.Parser.«command_Cbv_simproc_decl_(_):=_»",
    "Lean.Parser.«command_Dsimproc_decl_(_):=_»",
    "Lean.Parser.«command_Simproc_decl_(_):=_»",
    "Lean.Parser.«command__Builtin_cbv_simproc____(_):=_»",
    "Lean.Parser.«command__Builtin_dsimproc__[_]_(_):=_»",
    "Lean.Parser.«command__Builtin_simproc__[_]_(_):=_»",
    "Lean.Parser.«command__Cbv_simproc____(_):=_»",
    "Lean.Parser.«command__Dsimproc__[_]_(_):=_»",
    "Lean.Parser.«command__Simproc__[_]_(_):=_»",
];

fn is_simproc_command(kind: &Name) -> bool {
    SIMPROC_COMMANDS
        .iter()
        .any(|k| Name::from_display(k).is_ok_and(|n| n == *kind))
}

/// Whether the right side of a `macro` / `macro_rules` alternative is a template: a quotation
/// (under `macroRhs` for `macro`) whose antiquotations are identifiers (`$x`, `$x:k`, splices
/// of them); anything else (`do`, a function call, `$(f x)`, a quotation inside other code) is
/// Lean code (D3.2: "whose right side is a quotation without code").
fn is_template(rhs: &Syntax) -> bool {
    let quot = if rhs.is_of_kind(&Name::from_parts(&[
        "Lean", "Parser", "Command", "macroRhs",
    ])) {
        rhs.get_arg(0)
    } else {
        rhs
    };
    is_data(quot)
        && quot
            .top_down(false)
            .filter(|n| n.is_antiquot())
            .all(|a| a.get_arg(2).is_ident())
}

/// **InForce of a command** (step S4i; rule E, D3.2 cases 2, 3, 5 and the `decl:<form>` sites
/// of the door table). The content of quotations is data and is not searched, but for the terms
/// of their antiquotations. Returns the entries first by position.
pub(crate) fn registrations(stx: &Syntax, ctx: &RegistrationContext<'_>) -> Registrations {
    let mut out = Registrations::default();
    let module = ctx.module.clone();
    let kind = stx.get_kind();
    let rule = |why: String| UserCodeEntry::Rule {
        kind: kind.clone(),
        why,
        module: module.clone(),
    };
    if opened_auto_param(ctx.open_decls) {
        note_auto_param(ctx, &mut out);
    }
    // Case 3: the declaring commands.
    if kind_is(stx, &["Lean", "Parser", "Command", "elab"])
        || kind_is(stx, &["Lean", "Parser", "Command", "elab_rules"])
    {
        out.entries.push(rule("elaborator".to_owned()));
    } else if is_simproc_command(&kind) {
        out.entries.push(rule("simproc".to_owned()));
        // `simproc_pattern% e => f`: the declaration is the last identifier, resolved as
        // `realizeGlobalConstNoOverload` does; the declaring commands name it first.
        let pattern = matches!(
            kind.last_str(),
            Some(
                "simprocPattern"
                    | "simprocPatternBuiltin"
                    | "cbvSimprocPattern"
                    | "cbvSimprocPatternBuiltin"
            )
        );
        let id = if pattern {
            stx.get_args().iter().rev().find(|a| a.is_ident())
        } else {
            stx.get_args().iter().find(|a| a.is_ident())
        };
        if let Some(id) = id {
            let local = id.get_id().erase_macro_scopes();
            let name = if pattern {
                (ctx.resolve)(id)
            } else {
                Some(ctx.namespace.append(&local))
            };
            // A template's identifier for a declaration that exists: which one is not known.
            out.simproc_unknown |= name.is_none() && id.get_id().has_macro_scopes();
            out.simprocs
                .push(name.unwrap_or_else(|| ctx.namespace.append(&local)));
        }
    } else if kind_is(stx, &["Lean", "Parser", "Command", "deprecatedSyntax"]) {
        // `deprecated_syntax K … | alt => code` (`Lean/Elab/BuiltinCommand.lean:810-855`): the
        // replacement code runs where a node of kind K is elaborated later.
        let alt = Name::from_parts(&["Lean", "Parser", "Term", "matchAlt"]);
        if stx.top_down(false).any(|n| n.is_of_kind(&alt)) {
            out.entries.push(UserCodeEntry::DeclarationForm {
                form: "deprecatedSyntax".to_owned(),
                module: module.clone(),
            });
        }
    } else if let Some(rhss) = rule_right_sides(stx) {
        let code_rule = matches!(
            kind.last_str(),
            Some("macro" | "macro_rules" | "binderPredicate")
        );
        // Finding F-3: a pattern that takes a part out of a quotation. Only `macro_rules` has
        // patterns of its own (the arguments of `macro`, `notation` and the mixfix commands
        // bind whole arguments of the use); a `match` on the right side is code already.
        if !ctx.door_templates_exempt && has_opening_pattern(stx) {
            out.entries
                .push(rule("a pattern variable below a quotation".to_owned()));
        }
        for (at, rhs) in rhss.into_iter().enumerate() {
            let template = ctx.macro_template.unwrap_or_else(|| is_template(rhs));
            if code_rule && !ctx.code_as_template && !template {
                out.entries.push(rule("code on the right side".to_owned()));
                break;
            }
            if ctx.door_templates_exempt {
                continue;
            }
            if let Some(door) = rule_rhs_door(rhs) {
                out.entries
                    .push(rule(format!("door {door} on the right side")));
                break;
            }
            // Step S4l, entry 5 (b) (finding B-F6): an in-force marker the walk knows (an
            // attribute instance, an `autoParam` head, a registering command; a `deriving`
            // clause is none since step S4s) on the right side, the outermost quotations transparent: the rule puts
            // it where it is used, as a door kind.
            if let Some(marker) = rhs_marker(rhs, ctx).filter(|_| !ctx.rhs_markers_ignored) {
                out.auto_param |= marker == AUTO_PARAM;
                out.entries
                    .push(rule(format!("in-force marker {marker} on the right side")));
                break;
            }
            // Fix turn 7 of package 9 of step S4w: the attribute the rule itself makes.
            if let Some(why) = rule_attrs::attribute_made(stx, at, rhs, ctx) {
                out.entries.push(rule(why));
                break;
            }
        }
    }
    let decl = crate::env::context::declared_names(stx)
        .first()
        .map_or_else(Name::anonymous, |d| d.name.clone());
    walk(stx, &decl, Level::Command, ctx, &mut out);
    out.auto_tactic_kinds.sort();
    out.auto_tactic_kinds.dedup();
    out
}

/// The first in-force marker of a rule's right side (step S4l, entry 5 (b)): the walk's
/// entries for every node of the right side, quotations included (their content is what the
/// rule produces), and the registering commands of [`registrations`] on its nodes.
///
/// It finds every attribute the right side holds, in an instance (`@[…]`, `attribute […]`) or
/// not. The one that IS the right side is [`rule_attrs::attribute_made`]'s.
fn rhs_marker(rhs: &Syntax, ctx: &RegistrationContext<'_>) -> Option<String> {
    let made = rule_attrs::right_side_attribute(rhs, ctx);
    // Pre-order, each node with its level in the right side.
    let mut todo = vec![(rhs, Level::Command)];
    while let Some((n, level)) = todo.pop() {
        if kind_is(n, &ATTR_INSTANCE) || kind_is(n, &ATTRIBUTE_COMMAND) {
            // The walk goes into these itself, and only it knows where the attribute stands (a
            // parser attribute in the modifiers is exempt); left are the quotations in them.
            let quotations = n.top_down(false).filter(|q| is_data(q));
            todo.extend(quotations.map(|q| (q, Level::Command)));
        } else {
            let args = children_but_scope_name(n).into_iter().rev();
            todo.extend(args.map(|(i, a)| (a, level.of_child(n, i))));
        }
        // `made` is not asked here, nor by the walk of the node `cat.quot` around it (its parts
        // are on the stack).
        let holds_made =
            |m: &Syntax| std::ptr::eq(m, n) || n.get_args().iter().any(|a| std::ptr::eq(m, a));
        if is_data(n) || made.is_some_and(holds_made) {
            continue;
        }
        let mut tmp = Registrations::default();
        walk(n, &Name::anonymous(), level, ctx, &mut tmp);
        if marker_command(&n.get_kind()) {
            return Some(n.get_kind().to_string());
        }
        if let Some(e) = tmp.entries.first() {
            return Some(match e {
                UserCodeEntry::Attribute { attr, .. } => format!("attribute {attr}"),
                UserCodeEntry::DeclarationForm { form, .. } => form.clone(),
                other => format!("{other:?}"),
            });
        }
    }
    None
}

/// Whether `t` is an identifier or a name literal that may name the constant `autoParam`: its
/// last component is that word (step S4l, entry 5 (a); without a resolution since step S4w, part
/// B, entry S4w-70). Lean evaluates the user's `Syntax` constant of an `autoParam T c` binder
/// type at each use (`Lean/Elab/App.lean:827-854`, `evalSyntaxConstant`), whatever form the head
/// was written in (`@autoParam T c`, `_root_.autoParam`, with universe arguments).
///
/// The word is not resolved, for the place where it stands need not be the scope it is read in:
/// a stored tactic is elaborated at the use of its binder (`Lean/Elab/Binders.lean:64-85`; real
/// Lean: `p11_auto_param_stored`), a macro makes it of a name literal or of an identifier of its
/// use (`p11_auto_param_mk_ident`), `open _root_ renaming autoParam → x` gives it another name
/// (`p11_auto_param_renamed`, [`opened_auto_param`]). The functions the port runs in a macro
/// ([`crate::command::macro_eval`]) make a name of literals and of identifiers of the use only,
/// with `++` by components, so its last component is written in one of them. The cost: a field or
/// a constructor of that name is an entry as well.
fn names_auto_param(t: &Syntax, ctx: &RegistrationContext<'_>) -> bool {
    let named = |n: &Name| n.erase_macro_scopes().last_str() == Some(AUTO_PARAM);
    #[cfg(feature = "instrument-faults")]
    if planted::is(planted::Fault::AutoParamResolved) {
        let other = |c: Name| c != Name::mk_simple("autoParam");
        if !t.is_ident() || (ctx.resolve)(t).is_some_and(other) {
            return false;
        }
    }
    #[cfg(not(feature = "instrument-faults"))]
    let _ = ctx;
    if t.is_ident() {
        return named(t.get_id());
    }
    // `Syntax.isNameLit?` (`Init/Meta/Defs.lean:1270-1281`).
    is_lit(crate::syntax::kinds::name_lit(), t)
        .and_then(|text| text.strip_prefix('`'))
        .and_then(|body| Name::from_display(body).ok())
        .is_some_and(|n| named(&n))
}

/// Whether an `open N renaming autoParam → x` is in force: then `x` names the constant, also in a
/// tactic stored before (real Lean: `p11_auto_param_opened`). A command `open` is no leaf, so the
/// first command behind it has the entry; one in a term writes the word there.
fn opened_auto_param(open_decls: &[OpenDecl]) -> bool {
    #[cfg(feature = "instrument-faults")]
    if planted::is(planted::Fault::AutoParamResolved) {
        return false;
    }
    let is = |n: &Name| n.last_str() == Some(AUTO_PARAM);
    open_decls.iter().any(|d| match d {
        OpenDecl::Explicit { id, decl_name } => is(decl_name) && !is(id),
        OpenDecl::Simple { .. } => false,
    })
}

/// The children of `t` a search for names goes on with: not the name a `section`, a `namespace`
/// or an `end` writes, which is no term (`Lean/Parser/Command.lean:347-386`).
fn children_but_scope_name(t: &Syntax) -> Vec<(usize, &Syntax)> {
    let is = |k: &str| kind_is(t, &["Lean", "Parser", "Command", k]);
    let names_a_scope = is("section") || is("namespace") || is("end");
    let is_name = |a: &Syntax| {
        a.is_ident()
            || (a.is_of_kind(crate::syntax::kinds::null())
                && a.get_args().first().is_some_and(Syntax::is_ident))
    };
    let children = t.get_args().iter().enumerate();
    children
        .filter(|(_, a)| !(names_a_scope && is_name(a)))
        .collect()
}

/// Whether the word `autoParam` stands in the quotation `stx` ([`names_auto_param`]): what a
/// quotation holds can become syntax of a command, by a macro or by code.
fn quotes_auto_param(stx: &Syntax, ctx: &RegistrationContext<'_>) -> bool {
    #[cfg(feature = "instrument-faults")]
    if ctx.rhs_markers_ignored || planted::is(planted::Fault::AutoParamResolved) {
        return false;
    }
    let mut stack = vec![stx];
    while let Some(t) = stack.pop() {
        if names_auto_param(t, ctx) {
            return true;
        }
        stack.extend(children_but_scope_name(t).into_iter().map(|(_, a)| a));
    }
    false
}

/// The entry of a command that writes the word `autoParam`, once ([`names_auto_param`]).
fn note_auto_param(ctx: &RegistrationContext<'_>, out: &mut Registrations) {
    if !std::mem::replace(&mut out.auto_param, true) {
        out.entries.push(UserCodeEntry::DeclarationForm {
            form: AUTO_PARAM.to_owned(),
            module: ctx.module.clone(),
        });
    }
}

/// The form of an entry for `autoParam`.
const AUTO_PARAM: &str = "autoParam";

/// Where a node stands in a command, for the exemption of parser attributes ([`AttrPlace`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Level {
    /// It is a command: the command itself, one of a `mutual` block, of a sequence, behind
    /// `… in`, or the content of a right side's quotation.
    Command,
    /// It stands in the modifiers of a declaration that is a command.
    Modifiers,
    /// Below a command: in its value, on a `let rec` or a `where` function. A declaration that a
    /// term holds as an argument is no command here: a rule may take it apart. That holds for a
    /// term of a user's kind `X.quot` too (real Lean: `t8_q3`).
    Below,
    /// It is the node `cat.quot` of a quotation `` `(cat| …) ``, which stands alone in a node
    /// `Lean.Parser.Term.quot`: by that place, not by its kind's last component.
    Quotation,
}

impl Level {
    /// The level of the `index`-th child of `parent`, itself at this level
    /// (`Command.declaration := declModifiers >> …`, `Lean/Parser/Command.lean`).
    fn of_child(self, parent: &Syntax, index: usize) -> Level {
        #[cfg(feature = "instrument-faults")]
        if planted::is(planted::Fault::ParserAttributesExemptEverywhere) {
            return Level::Modifiers;
        }
        match self {
            Level::Command => {
                let is = |k: &str| kind_is(parent, &["Lean", "Parser", "Command", k]);
                if is("declaration") {
                    if index == 0 {
                        Level::Modifiers
                    } else {
                        Level::Below
                    }
                } else if is("mutual")
                    || is("in")
                    || is("macroRhs")
                    || parent.is_of_kind(crate::syntax::kinds::null())
                {
                    Level::Command
                } else if is_data(parent) {
                    if parent.get_args().len() == 1 {
                        Level::Quotation
                    } else {
                        Level::Command
                    }
                } else {
                    #[cfg(feature = "instrument-faults")]
                    if parent.is_quot() && planted::is(planted::Fault::UserQuotKeepsCommand) {
                        return Level::Command;
                    }
                    Level::Below
                }
            }
            Level::Quotation => Level::Command,
            Level::Modifiers => Level::Modifiers,
            Level::Below => Level::Below,
        }
    }
}

/// The attributes (in an instance or in none), deriving clauses, explicit `autoParam`s and `by`
/// defaults of a command, outside quotations and in the terms of their antiquotations (S4w-65).
/// `level`: where `stx` stands.
fn walk(
    stx: &Syntax,
    decl: &Name,
    level: Level,
    ctx: &RegistrationContext<'_>,
    out: &mut Registrations,
) {
    if names_auto_param(stx, ctx) {
        note_auto_param(ctx, out);
        return;
    }
    let Syntax::Node(_) = stx else {
        return;
    };
    if is_data(stx) {
        if quotes_auto_param(stx, ctx) {
            note_auto_param(ctx, out);
        }
        for term in code_in_data(stx, false) {
            walk(term, decl, Level::Below, ctx, out);
        }
        return;
    }
    if kind_is(stx, &ATTRIBUTE_COMMAND) {
        // `attribute "[" sepBy1 (eraseAttr <|> attrInstance) ", " "]" many1 ident`.
        let ids: Vec<&Syntax> = stx
            .get_arg(4)
            .get_args()
            .iter()
            .filter(|i| i.is_ident())
            .collect();
        let needs_simproc = stx.get_arg(2).get_args().iter().any(|a| {
            kind_is(a, &["Lean", "Parser", "Term", "attrInstance"])
                && attribute_name(a.get_arg(1)).is_some_and(|n| {
                    matches!(door_table().attrs.get(&n), Some(AttrClass::RunsIfSimproc))
                })
        });
        let mut simproc = Some(false);
        for id in ids.iter().filter(|_| needs_simproc) {
            match (ctx.resolve)(id).map(|c| (ctx.is_simproc)(&c)) {
                Some(Some(false)) => {}
                Some(Some(true)) => simproc = Some(true),
                _ => {
                    if simproc != Some(true) {
                        simproc = None;
                    }
                }
            }
        }
        let decl = ids
            .first()
            .map_or_else(Name::anonymous, |i| i.get_id().clone());
        let place = if level == Level::Below {
            AttrPlace::Elsewhere
        } else {
            AttrPlace::AttributeCommand
        };
        for a in stx.get_arg(2).get_args() {
            attribute_entry(a, &decl, simproc, place, ctx, out);
            walk_attribute(a, &decl, ctx, out);
        }
        return;
    }
    if kind_is(stx, &ATTR_INSTANCE) {
        let place = if level == Level::Modifiers {
            AttrPlace::Declaration
        } else {
            AttrPlace::Elsewhere
        };
        attribute_entry(stx, decl, Some(false), place, ctx, out);
        walk_attribute(stx, decl, ctx, out);
        return;
    }
    if let Some(attr) = rule_attrs::outside_an_instance(stx, ctx) {
        out.entries.push(UserCodeEntry::Attribute {
            attr,
            decl: decl.clone(),
            module: ctx.module.clone(),
        });
    }
    if kind_is(stx, &["Lean", "Parser", "Command", "derivingClass"]) {
        // Step S4s, entry 0: a deriving clause registers no user code whatever its class (the
        // module documentation); its class term is no attribute, `autoParam` or `by` default.
        return;
    }
    if kind_is(stx, &BINDER_TACTIC) {
        for n in stx.top_down(false) {
            if let Syntax::Node(_) = n {
                let k = n.get_kind();
                // The row of `decide` is conditional on the node's configuration (D3.2 (d)):
                // the test is applied here, where the node is still seen, so that a plain
                // `by decide` default (Plausible's `oneOf`) is not a door in the importers.
                let plain_decide = kind_is(n, &["Lean", "Parser", "Tactic", "decide"])
                    && !decide_may_run_native(n);
                if !k.eq_str("null") && !plain_decide {
                    out.auto_tactic_kinds.push(k);
                }
            }
        }
    }
    for (i, a) in children_but_scope_name(stx) {
        walk(a, decl, level.of_child(stx, i), ctx, out);
    }
}

/// What [`attribute_entry`] leaves of an element `a` of a list of instances: the inside of the
/// instance's attribute, where an attribute stands in no instance; an element that is no
/// instance (an erasure, a node a splice put there) whole.
fn walk_attribute(a: &Syntax, decl: &Name, ctx: &RegistrationContext<'_>, out: &mut Registrations) {
    let left = if kind_is(a, &ATTR_INSTANCE) {
        a.get_arg(1).get_args()
    } else {
        std::slice::from_ref(a)
    };
    for inner in left {
        walk(inner, decl, Level::Below, ctx, out);
    }
}

/// Where an attribute instance stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AttrPlace {
    /// In the modifiers of a declaration that is a command ([`Level::Modifiers`]).
    Declaration,
    /// In an `attribute […] ids` command.
    AttributeCommand,
    /// Elsewhere: on a `let rec` or a `where` function, on a field, on another command, in a
    /// command that a term holds as an argument.
    Elsewhere,
}

impl AttrPlace {
    /// Whether the parser attribute `name` is exempt here: where the port reads the parser it
    /// registers from the text (`decl:parserDescr` of the door table), which is the attribute of
    /// the declaration itself and the one of an `attribute` command (followed, or a gap of its
    /// own). On a `let rec` nothing follows it (real Lean: `t7_p1` to `t7_p3`).
    ///
    /// `@[attr_parser]` on a declaration is not exempt (fix turn 7 of package 9): it makes
    /// attributes of nodes whose kind is not the declaration (`leadingNode k …`), so a rule for
    /// `k` that was judged as the rule of a term is then the rule of an attribute
    /// ([`rule_attrs`]). `syntax … : attr` is followed as a command and does not come here.
    fn exempts_parser_attribute(self, name: &Name) -> bool {
        match self {
            AttrPlace::Declaration => !name.eq_str("attr_parser"),
            AttrPlace::AttributeCommand => true,
            AttrPlace::Elsewhere => false,
        }
    }
}

/// One `attrInstance` or `eraseAttr` of a command, with the tagged constant.
///
/// **The one point that decides about a macro written as Lean code** (fix turn 6 of package 9
/// of step S4w): the row `attr macro` of the door table (`data/doors.tsv`) has no exemption, so
/// every entry of the `macro` attribute that a command outside the toolchain makes is user
/// code in force: from this command on in the file, and at the header of every importer (the
/// summary's `user_code`). Asked is the attribute alone: not the body of the definition, nor
/// whether it is read at all, nor the kind, the attribute kind (`local`, `scoped`) or where the
/// constant comes from. The reason: `expandMacroImpl?` runs the function wherever Lean meets a
/// node of the kind (terms, tactics, `do` elements, attributes, stored tactics, templates),
/// and what it makes there no question of the port was asked about (real Lean: the fixtures
/// `c5*`, `d6_use`, `d6_foreign3`, `t6_do_*`). An attribute WRITTEN in a template's quotation
/// (`@[…]`, `attribute […]`) is asked here too, when the rule that holds it is made
/// ([`rhs_marker`]). An attribute written in NO instance (inside another attribute, as the
/// argument of a term) is asked at the command that writes it as well
/// ([`rule_attrs::outside_an_instance`]), since a rule can put it into one; and one that a rule
/// MAKES from another is judged at that rule ([`rule_attrs::attribute_made`]). So no `macro`
/// attribute is applied without an entry. `lemma` of Mathlib is such an entry: a named gap until
/// item `s4w-macro-code`.
fn attribute_entry(
    a: &Syntax,
    decl: &Name,
    simproc: Option<bool>,
    place: AttrPlace,
    ctx: &RegistrationContext<'_>,
    out: &mut Registrations,
) {
    let erase = kind_is(a, &["Lean", "Parser", "Command", "eraseAttr"]);
    let name = if erase {
        let id = a.get_arg(1);
        id.is_ident().then(|| id.get_id().erase_macro_scopes())
    } else if kind_is(a, &["Lean", "Parser", "Term", "attrInstance"]) {
        match attribute_as_elaborated(a.get_arg(1), ctx.attr_macro_in_force) {
            AttrElaborated::Named(name) => name,
            AttrElaborated::MacroInForce(kind) => {
                out.entries.push(UserCodeEntry::Attribute {
                    attr: kind,
                    decl: decl.clone(),
                    module: ctx.module.clone(),
                });
                return;
            }
        }
    } else {
        return;
    };
    let Some(name) = name else {
        // Lean's "Unknown attribute": a name that resolves to nothing is a registration (D3.3).
        out.entries.push(UserCodeEntry::Attribute {
            attr: Name::anonymous(),
            decl: decl.clone(),
            module: ctx.module.clone(),
        });
        return;
    };
    #[cfg(feature = "instrument-faults")]
    if name.eq_str("macro") && planted::is(planted::Fault::MacroAttributeNotAsked) {
        return;
    }
    if (ctx.is_parser_attribute)(&name) && place.exempts_parser_attribute(&name) {
        return;
    }
    // `attribute [-a] c`: Lean runs the attribute's `erase` (`Lean/Attributes.lean`,
    // `eraseAttribute`); for a toolchain attribute that is toolchain code, which evaluates
    // nothing the user wrote (an `R` row's code runs at `add` or later from the entries, and the
    // entries left in force are registrations of their own); only the `erase` of a user
    // attribute is user code (D3.2: "`attribute [-a]` with a user `a`").
    let verdict = attribute_verdict(&name, simproc);
    let registers = if erase {
        matches!(verdict, Some(AttrRegistration::NotToolchain))
    } else {
        verdict.is_some()
    };
    if registers {
        out.entries.push(UserCodeEntry::Attribute {
            attr: name,
            decl: decl.clone(),
            module: ctx.module.clone(),
        });
    }
}

#[cfg(test)]
mod tests;
