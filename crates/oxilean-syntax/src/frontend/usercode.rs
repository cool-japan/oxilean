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
/// command and is not searched; the quotation node's own kind is.
pub(crate) fn door_kind_in(stx: &Syntax) -> Option<Name> {
    door_kind_with(stx, door_table())
}

fn door_kind_with(stx: &Syntax, table: &DoorTable) -> Option<Name> {
    let Syntax::Node(_) = stx else {
        return None;
    };
    if let Some(k) = door_kind_with_own(stx, table) {
        return Some(k);
    }
    if is_data(stx) {
        return None;
    }
    stx.get_args().iter().find_map(|a| door_kind_with(a, table))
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
/// template); quotations nested in a template stay data.
fn rhs_door_with(stx: &Syntax, table: &DoorTable) -> Option<Name> {
    let Syntax::Node(_) = stx else {
        return None;
    };
    if let Some(k) = door_kind_with_own(stx, table) {
        return Some(k);
    }
    if is_data(stx) {
        return stx.get_args().iter().find_map(|a| door_kind_with(a, table));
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
    /// `resolveGlobalConstNoOverload` in the command's scope.
    pub(crate) resolve: &'a dyn Fn(&Name) -> Option<Name>,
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
    /// `isValidSyntaxNodeKind`, the kinds of scoped parsers that are not active included.
    pub(crate) is_kind: &'a dyn Fn(&Name) -> bool,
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
    /// The node kinds of the `by` defaults of its binders and fields (`binderTactic`).
    pub(crate) auto_tactic_kinds: Vec<Name>,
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
/// of the door table). The content of quotations is data and is not searched. Returns the
/// entries first by position.
pub(crate) fn registrations(stx: &Syntax, ctx: &RegistrationContext<'_>) -> Registrations {
    let mut out = Registrations::default();
    let module = ctx.module.clone();
    let kind = stx.get_kind();
    let rule = |why: String| UserCodeEntry::Rule {
        kind: kind.clone(),
        why,
        module: module.clone(),
    };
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
                (ctx.resolve)(&local).unwrap_or_else(|| ctx.namespace.append(&local))
            } else {
                ctx.namespace.append(&local)
            };
            out.simprocs.push(name);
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
            let args = n.get_args().iter().enumerate().rev();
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

/// Whether an identifier may name the constant `autoParam` (step S4l, entry 5 (a); finding
/// B-F3): Lean evaluates the user's `Syntax` constant of an `autoParam T c` binder type at
/// each use (`Lean/Elab/App.lean:827-854`, `evalSyntaxConstant`), whatever form the head was
/// written in. The identifier resolves (`resolveGlobalConstNoOverload` in the scope: through
/// `open … renaming`, `export`) to `autoParam`, or does not resolve to one constant and its
/// last component is `autoParam` (`_root_.autoParam`, an ambiguous or unknown name: the
/// default, the wide side). Every occurrence counts, not only the head of an application
/// (`@autoParam T c` is `Term.explicit` around the identifier, parentheses and universe
/// arguments wrap it).
fn may_name_auto_param(id: &Syntax, ctx: &RegistrationContext<'_>) -> bool {
    let auto_param = Name::mk_simple("autoParam");
    let n = id.get_id().erase_macro_scopes();
    match (ctx.resolve)(&n) {
        Some(c) => c == auto_param,
        None => n.last_str() == Some("autoParam"),
    }
}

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
/// defaults of a command, outside quotations. `level`: where `stx` stands.
fn walk(
    stx: &Syntax,
    decl: &Name,
    level: Level,
    ctx: &RegistrationContext<'_>,
    out: &mut Registrations,
) {
    if stx.is_ident() && may_name_auto_param(stx, ctx) {
        let entry = UserCodeEntry::DeclarationForm {
            form: "autoParam".to_owned(),
            module: ctx.module.clone(),
        };
        if !out.entries.contains(&entry) {
            out.entries.push(entry);
        }
        return;
    }
    let Syntax::Node(_) = stx else {
        return;
    };
    if is_data(stx) {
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
            match (ctx.resolve)(&id.get_id().erase_macro_scopes()).map(|c| (ctx.is_simproc)(&c)) {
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
    for (i, a) in stx.get_args().iter().enumerate() {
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
mod tests {
    use super::*;
    use crate::frontend::{FileConfig, Frontend};

    fn parse(text: &str) -> Vec<Syntax> {
        let frontend = Frontend::toolchain().expect("shipped data");
        frontend
            .parse_file(text, &FileConfig::plain("A.lean"))
            .commands
            .into_iter()
            .map(|c| c.output.syntax)
            .collect()
    }

    fn first_door(text: &str) -> Option<String> {
        parse(text)
            .iter()
            .find_map(door_kind_in)
            .map(|k| k.to_string())
    }

    /// Every simproc command kind of the list is a command kind of the shipped data, and every
    /// command kind of the data that declares a simproc is in the list.
    #[test]
    fn simproc_commands_are_the_datas() {
        let kinds = crate::frontend::cmdkinds::toolchain_kinds();
        for k in SIMPROC_COMMANDS {
            let n = Name::from_display(k).expect("a kind");
            assert!(kinds.contains_key(&n), "{k}");
        }
        // Derived from the data (step S4l): the kinds whose macro or elaborator is of a module
        // of the simproc registrations.
        let text = crate::grammar::embedded::CORE_CMDKINDS;
        let modules = [
            "Init.Simproc",
            "Init.CbvSimproc",
            "Lean.Elab.Tactic.Simproc",
            "Lean.Elab.Tactic.CbvSimproc",
        ];
        let mut in_data: Vec<String> = text
            .lines()
            .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
            .filter(|v| {
                ["macros", "elabs"].iter().any(|f| {
                    v[*f].as_array().is_some_and(|a| {
                        a.iter()
                            .any(|e| modules.contains(&e["module"].as_str().unwrap_or_default()))
                    })
                })
            })
            .filter_map(|v| v["kind"].as_str().map(str::to_owned))
            .collect();
        in_data.sort();
        let mut listed: Vec<String> = SIMPROC_COMMANDS
            .iter()
            .map(|k| Name::from_display(k).expect("a kind").to_string())
            .collect();
        listed.sort();
        assert_eq!(in_data, listed);
    }

    #[test]
    fn table_reads_whole() {
        let t = door_table();
        assert!(t.malformed.is_empty(), "malformed rows: {:?}", t.malformed);
        assert_eq!(t.kinds.len(), 33);
        assert_eq!(t.attrs.len(), 189);
        assert_eq!(t.regs.len(), 123);
        assert_eq!(t.sites.len(), 31);
        let n = t
            .attrs
            .values()
            .filter(|c| matches!(c, AttrClass::NotRegistration(_)))
            .count();
        assert_eq!(n, 51);
        assert_eq!(
            t.kinds.get(&table_name("Lean.Parser.Term.dynamicQuot")),
            Some(&KindCondition::QuotParserDecl)
        );
        assert!(t.sites.iter().any(|(s, by, times)| s
            == &table_name("Lean.Parser.addBuiltinParser")
            && by == "toolchain"
            && times == "init,parse"));
    }

    /// **Every class of the table's `site` rows has a route of the driver** (step S4l, entries
    /// 4 and 7; finding B2-F2 of the second review of S4i to S4k): a site row names what Lean
    /// evaluates later by the class of declaration that feeds it. For an `attr:<a>|<b>` class
    /// every attribute is an `R` row (the walk makes its application a registration); for every
    /// other class the list below NAMES the route of the driver (a description, read against
    /// the callers of the registering function in the pinned sources; the test does not run
    /// the route). A class the list does not name fails here, and so does any new, changed or
    /// removed (site, class) pair of the table (the frozen list `SITES`, step S4m, finding F5).
    #[test]
    fn every_site_class_has_a_route() {
        const ROUTES: &[(&str, &str)] = &[
            // `registerSimproc` / `registerCbvSimproc` (`Lean/Elab/Tactic/Simproc.lean:40-46`,
            // `CbvSimproc.lean:60`): the `simproc` / `dsimproc` macros and the pattern commands
            // (`SIMPROC_COMMANDS`, the walk's simproc declarations); `@[simp]` on one
            // (`R-if-simproc` rows, `is_simproc`).
            (
                "decl:simproc",
                "SIMPROC_COMMANDS and R-if-simproc attributes",
            ),
            // `processExplicitArg`, `processNoField`, `printStructure`, `delabParamsAux`: the
            // constant `autoParam` however written (`may_name_auto_param`), also on a rule's
            // right side (`rhs_marker`).
            (
                "decl:autoParam",
                "may_name_auto_param in the walk and in rhs_marker",
            ),
            // `evalReplacementUnsafe`: only `deprecated_syntax` declares an entry
            // (`Lean/Elab/BuiltinCommand.lean:841-855`): the walk's `deprecatedSyntax` entry.
            ("decl:deprecatedSyntax", "the walk's deprecatedSyntax entry"),
            // `compileParserDescrCore.visit`: a `ParserDescr` constant of a parser attribute,
            // evaluated by the port from its text, else a gap (`decl:parserDescr`, S-U0).
            (
                "decl:parserDescr",
                "ParserDescr terms evaluated from text or the hatch gap",
            ),
            // `formatterForKindUnsafe`, `parenthesizerForKindUnsafe`, `kwImpl`, `withAtoms`:
            // the formatter of a kind is a `formatter` / `parenthesizer` attribute (R rows) or
            // compiled from the kind's parser (`syntax`: the description the port evaluates).
            (
                "decl:kind",
                "formatter/parenthesizer attributes (R rows) and syntax descriptions",
            ),
            // `evalPanelWidgets`: only `show_panel_widgets` adds (`Lean/Widget/Commands.lean`),
            // a door kind of the table (`Lean.Widget.showPanelWidgetsCmd`).
            (
                "decl:show_panel_widgets",
                "the door kind Lean.Widget.showPanelWidgetsCmd",
            ),
            // `getFolderCoreUnsafe`: `registerFolder` (`ConstantFold.lean:853`) has no caller
            // in the toolchain: only user code reaches it, itself a door or an initializer.
            ("code:folderExt", "no toolchain caller of registerFolder"),
            // `addBuiltinParser`: toolchain code only.
            ("toolchain", "toolchain code"),
            // `runModInit`: the module initializers (`initializers.rs`, `Initializer` entries).
            ("init", "initializer_findings"),
            // `mkLazyImportedParser`: `parser` names the parser attributes of every category
            // (`registerParserAttribute`, `Lean/Parser/Extension.lean`), not one attribute: the
            // registrations the port's tracker follows, an imported parser compiled from its
            // summary's description or a gap (`ParserEnv`, S-U0 hatches).
            (
                "attr:parser",
                "the parser tracker and the summaries' descriptions",
            ),
        ];
        // The 31 `site` rows of `data/doors.tsv` (round six, sha256 5b4f18f8…) as (site,
        // class) pairs (finding F5 of the final check of S4l): a new site row, a changed class
        // or a removed row fails here, so a new evaluation site of an existing class (the
        // case of finding B-F2) cannot pass without this list, and the route above, being
        // looked at again.
        const SITES: &[(&str, &str)] = &[
            ("Lean.LibrarySuggestions.getSelectorImpl", "attr:library_suggestions"),
            ("Lean.Meta.Simp.getSimprocFromDeclImpl", "decl:simproc"),
            ("Lean.Parser.addBuiltinParser", "toolchain"),
            ("Lean.ParserCompiler.CombinatorAttribute.runDeclFor", "attr:combinator_formatter|combinator_parenthesizer"),
            ("Lean.ParserCompiler.registerParserCompiler", "attr:run_parser_attribute_hooks|run_builtin_parser_attribute_hooks"),
            ("Lean.PrettyPrinter.Formatter.formatterForKindUnsafe", "decl:kind"),
            ("Lean.PrettyPrinter.Parenthesizer.parenthesizerForKindUnsafe", "decl:kind"),
            ("Lean.Widget.evalPanelWidgets", "decl:show_panel_widgets"),
            ("_private.Lean.Compiler.InitAttr.0.Lean.runInitAttrForMod", "attr:init"),
            ("_private.Lean.Compiler.InitAttr.0.Lean.runModInit", "init"),
            ("_private.Lean.Compiler.LCNF.Simp.ConstantFold.0.Lean.Compiler.LCNF.Simp.ConstantFold.getFolderCoreUnsafe", "code:folderExt"),
            ("_private.Lean.DocString.Markdown.0.Lean.Doc.blockRendererForUnsafe", "attr:doc_block_md"),
            ("_private.Lean.DocString.Markdown.0.Lean.Doc.inlineRendererForUnsafe", "attr:doc_inline_md"),
            ("_private.Lean.Elab.App.0.Lean.Elab.Term.ElabAppArgs.processExplicitArg", "decl:autoParam"),
            ("_private.Lean.Elab.DeprecatedSyntax.Basic.0.Lean.Elab.evalReplacementUnsafe", "decl:deprecatedSyntax"),
            ("_private.Lean.Elab.DocString.0.Lean.Doc.codeBlockExpandersForUnsafe", "attr:doc_code_block"),
            ("_private.Lean.Elab.DocString.0.Lean.Doc.codeBlockSuggestionsUnsafe", "attr:doc_code_block_suggestions"),
            ("_private.Lean.Elab.DocString.0.Lean.Doc.codeSuggestionsUnsafe", "attr:doc_code_suggestions"),
            ("_private.Lean.Elab.DocString.0.Lean.Doc.commandExpandersForUnsafe", "attr:doc_command"),
            ("_private.Lean.Elab.DocString.0.Lean.Doc.directiveExpandersForUnsafe", "attr:doc_directive"),
            ("_private.Lean.Elab.DocString.0.Lean.Doc.roleExpandersForUnsafe", "attr:doc_role"),
            ("_private.Lean.Elab.DocString.Builtin.Keywords.0.Lean.Doc.kwImpl", "decl:kind"),
            ("_private.Lean.Elab.DocString.Builtin.Keywords.0.Lean.Doc.withAtoms", "decl:kind"),
            ("_private.Lean.Elab.DocString.Builtin.Postponed.0.Lean.Doc.DeferredCheck.getHandlerUnsafe", "attr:deferred_doc_check"),
            ("_private.Lean.Elab.Print.0.Lean.Elab.Command.printStructure", "decl:autoParam"),
            ("_private.Lean.Elab.StructInst.0.Lean.Elab.Term.StructInst.processNoField", "decl:autoParam"),
            ("_private.Lean.Elab.Tactic.Try.0.Lean.Elab.Tactic.Try.mkTryEvalSuggestStxUnsafe", "attr:try_suggestion"),
            ("_private.Lean.Environment.0.Lean.finalizePersistentExtensions.loop", "attr:init"),
            ("_private.Lean.Parser.Extension.0.Lean.Parser.compileParserDescrCore.visit", "decl:parserDescr"),
            ("_private.Lean.Parser.Extension.0.Lean.Parser.mkLazyImportedParser", "attr:parser"),
            ("_private.Lean.PrettyPrinter.Delaborator.Builtins.0.Lean.PrettyPrinter.Delaborator.delabForallParamsWithSignature.delabParamsAux", "decl:autoParam"),
        ];
        let t = door_table();
        let mut table: Vec<(String, String)> = t
            .sites
            .iter()
            .map(|(site, class, _)| (site.to_string(), class.to_string()))
            .collect();
        table.sort();
        let mut frozen: Vec<(String, String)> = SITES
            .iter()
            .map(|(s, c)| ((*s).to_owned(), (*c).to_owned()))
            .collect();
        frozen.sort();
        assert_eq!(table, frozen, "the site rows of the door table changed");
        for (site, class, _) in &t.sites {
            if ROUTES.iter().any(|(c, _)| c == class) {
                continue;
            }
            if let Some(attrs) = class.strip_prefix("attr:") {
                for a in attrs.split('|') {
                    let row = t.attrs.get(&table_name(a));
                    assert!(
                        matches!(row, Some(AttrClass::Runs { .. })),
                        "site {site}: attribute {a} is not an R row: {row:?}"
                    );
                }
                continue;
            }
            assert!(
                ROUTES.iter().any(|(c, _)| c == class),
                "site {site}: the class {class} has no route of the driver"
            );
        }
    }

    /// An N row has the single form `attrnot:<source>`; the forms of earlier door rounds are
    /// refused when the table is loaded (the attribute is then no toolchain attribute, which is
    /// a registration), and `R undecided` stays R.
    #[test]
    fn n_rows_other_than_attrnot_are_refused() {
        let t = DoorTable::parse(
            "attr\ta1\tN\tattrnot:Lean/X.lean:1-2\n\
             attr\ta2\tN\tdata-fed:ref=x\n\
             attr\ta3\tN\tno-site-reachable:ref=y\n\
             attr\ta4\tR\tundecided\n",
        );
        assert_eq!(
            t.attrs.get(&table_name("a1")),
            Some(&AttrClass::NotRegistration(
                "attrnot:Lean/X.lean:1-2".to_owned()
            ))
        );
        assert_eq!(t.attrs.get(&table_name("a2")), None);
        assert_eq!(t.attrs.get(&table_name("a3")), None);
        assert_eq!(
            t.attrs.get(&table_name("a4")),
            Some(&AttrClass::Runs { undecided: true })
        );
        assert_eq!(
            t.malformed,
            vec![
                "attr\ta2\tN\tdata-fed:ref=x".to_owned(),
                "attr\ta3\tN\tno-site-reachable:ref=y".to_owned()
            ]
        );
    }

    #[test]
    fn attribute_verdicts() {
        let v = |s: &str, p| attribute_verdict(&table_name(s), p);
        // N rows: not registrations.
        for a in [
            "inline",
            "reducible",
            "instance",
            "ext",
            "norm_cast",
            "coe",
            "csimp",
        ] {
            assert_eq!(v(a, None), None, "{a}");
        }
        // R rows, decided and undecided.
        assert_eq!(
            v("term_elab", None),
            Some(AttrRegistration::Runs { undecided: false })
        );
        assert_eq!(
            v("unification_hint", None),
            Some(AttrRegistration::Runs { undecided: true })
        );
        // R-if-simproc: only on a simproc, or when the caller cannot tell.
        assert_eq!(v("simp", Some(false)), None);
        assert_eq!(v("simp", Some(true)), Some(AttrRegistration::RunsOnSimproc));
        assert_eq!(v("simp", None), Some(AttrRegistration::RunsOnSimproc));
        // Not a toolchain attribute: a user attribute or a name that resolves to nothing.
        assert_eq!(v("to_additive", None), Some(AttrRegistration::NotToolchain));
        assert_eq!(
            v("no_such_attribute", Some(false)),
            Some(AttrRegistration::NotToolchain)
        );
    }

    #[test]
    fn attribute_names_as_lean_names_them() {
        let cmds = parse("@[simp, inline, simproc] theorem t : True := trivial\n");
        let mut names = Vec::new();
        for c in &cmds {
            for n in c.top_down(false) {
                if n.is_of_kind(&Name::from_parts(&[
                    "Lean",
                    "Parser",
                    "Term",
                    "attrInstance",
                ])) {
                    if let Some(a) = attribute_name(n.get_arg(1)) {
                        names.push(a.to_string());
                    }
                }
            }
        }
        assert_eq!(names, ["simp", "inline", "simprocAttr"]);
    }

    /// The first gap of a file as `(command index, cause)` in words.
    fn first_gap(text: &str) -> Option<(Option<usize>, String)> {
        let frontend = Frontend::toolchain().expect("shipped data");
        let out = frontend.parse_file(text, &FileConfig::plain("A.lean"));
        out.commands
            .last()
            .map_or(&out.header.after, |c| &c.after)
            .unknown
            .clone()
            .map(|g| (g.command_index, format!("{:?}", g.cause)))
    }

    #[test]
    fn rule_e_in_the_driver() {
        // Known: N attributes, templates, `decide`, `simp`, `by`, `#check`.
        for text in [
            "@[simp] theorem t : True := trivial\n@[inline, reducible] def f := 1\ninstance : Inhabited Nat := ⟨1⟩\n",
            "notation \"one\" => (1 : Nat)\nmacro \"two\" : term => `(2)\nmacro_rules | `(tactic| trivial) => `(tactic| decide)\n",
            "example : 1 = 1 := by decide\nexample : 1 = 1 := by simp\n#check 1\n",
            "structure S where\n  x : Nat := 1\n  deriving Repr, BEq, DecidableEq\n",
            // Step S4s, entry 0: a class without a toolchain handler (Lean: "No deriving
            // handlers", nothing runs) is no entry of rule E either.
            "structure S where\n  x : Nat\n  deriving Countable\n",
            // N since door round six (attrnot rows): data only
            "@[pp_nodot] def f : Nat := 1\n@[inherit_doc f] def g : Nat := 1\n@[defeq] theorem t : (1 : Nat) = 1 := rfl\n",
        ] {
            assert_eq!(first_gap(text), None, "{text}");
        }
        // RunAt: a door in the tree, at its command and after.
        let g = first_gap("def a := 1\n#eval a\ndef b := 2\n").expect("a gap");
        assert_eq!(g.0, Some(1));
        assert!(
            g.1.contains("UserCodeRunAt") && g.1.contains("Lean.Parser.Command.eval"),
            "{g:?}"
        );
        let g = first_gap("example : 1 = 1 := by decide +native\n").expect("a gap");
        assert!(
            g.1.contains("UserCodeRunAt") && g.1.contains("decide"),
            "{g:?}"
        );
        let g = first_gap("variable (h : 1 = 1 := by native_decide)\ndef x := 1\n").expect("a gap");
        assert_eq!(g.0, Some(0));
        assert!(g.1.contains("nativeDecide"), "{g:?}");
        // InForce: an R attribute, an undecided one, a user attribute, a rule with code, a
        // template with a door, an explicit `autoParam`.
        for (text, what) in [
            ("@[term_elab foo] def f : Nat := 1\n", "term_elab"),
            ("@[unification_hint] def f : Nat := 1\n", "unification_hint"),
            ("@[to_additive] def f : Nat := 1\n", "to_additive"),
            ("def f : Nat := 1\nattribute [-my_attr] f\n", "my_attr"),
            (
                "macro \"t\" : tactic => do `(tactic| rfl)\n",
                "code on the right side",
            ),
            (
                "macro_rules | `(tactic| trivial) => `(tactic| decide +native)\n",
                "door Lean.Parser.Tactic.decide",
            ),
            (
                "elab \"e\" : term => pure (Lean.mkNatLit 1)\n",
                "elaborator",
            ),
            (
                "def f (h : autoParam (1 = 1) myTac) : Nat := 1\n",
                "autoParam",
            ),
        ] {
            let g = first_gap(text).unwrap_or_else(|| panic!("no gap: {text}"));
            assert!(
                g.1.contains("UserCodeInForce") && g.1.contains(what),
                "{text}: {g:?}"
            );
        }
    }

    /// Per command of `text`: the engine gap's name with the constant, or the after-state's
    /// cause, in words (`-` for a known command).
    fn quot_outcomes(text: &str) -> Vec<String> {
        quot_outcomes_of(&Frontend::toolchain().expect("shipped data"), text)
    }

    fn quot_outcomes_of(frontend: &Frontend, text: &str) -> Vec<String> {
        let out = frontend.parse_file(text, &FileConfig::plain("A.lean"));
        out.commands
            .iter()
            .map(|c| {
                let own = match &c.output.gap {
                    Some(crate::parser::EngineGap::UserCodeAtParse { decl, .. }) => {
                        format!("AT-PARSE {decl}")
                    }
                    Some(g) => format!("ENGINE {}", g.name()),
                    None => "parsed".to_owned(),
                };
                let after = match &c.after.unknown {
                    None => "-".to_owned(),
                    Some(g) => format!("{:?}", g.cause),
                };
                format!("{own} | {after}")
            })
            .collect()
    }

    /// The condition `quot-parser-decl` (step S4k): a dynamic quotation of parsed text whose
    /// identifier resolves to exactly one parser constant outside the toolchain is user code
    /// run at the parse of its command; a category, an alias, a toolchain constant, an
    /// unknown or ambiguous name are not.
    #[test]
    fn quot_parser_decl_at_the_parse() {
        let o = quot_outcomes(
            "import Lean\nopen Lean Parser\ndef myp : Parser := ident\ndef u : MacroM Syntax := `(myp| abc)\ndef v := 1\n",
        );
        // `open`, the parser's definition: known; the quotation's command: its own tree not
        // claimed, RunAt from it on
        assert!(o[1].starts_with("parsed | -"), "{o:?}");
        assert!(o[2].starts_with("AT-PARSE myp | UserCodeRunAt"), "{o:?}");
        assert!(o[2].contains("dynamicQuot"), "{o:?}");
        assert!(o[3].starts_with("parsed | UserCodeRunAt"), "{o:?}");
        // a category, an alias, a toolchain constant named in full: nothing evaluated
        for text in [
            "import Lean\nopen Lean\ndef u : MacroM Syntax := `(term| 1)\n",
            "import Lean\nopen Lean\ndef u : MacroM Syntax := `(num| 3)\n",
            "import Lean\nopen Lean\ndef u : MacroM Syntax := `(Lean.Parser.Term.hole| _)\n",
            // a description the port evaluates from the text (`syntax` abbreviation): the
            // gate `TextEvaluationDiffers`, not this row (audit (d))
            "import Lean\nopen Lean\nsyntax w9item := num <|> ident\ndef u : MacroM Syntax := `(w9item| 3)\n",
        ] {
            let o = quot_outcomes(text);
            assert!(o.iter().all(|l| l.starts_with("parsed | -")), "{text}: {o:?}");
        }
        // a written description that names a compiled user parser: Lean's
        // `compileParserDescr` evaluates `inner` (probe `check6/probes/dq6.lean` case 7)
        let o = quot_outcomes(
            "import Lean\nopen Lean Parser\ndef inner : Parser := ident\ndef d : ParserDescr := ParserDescr.parser ``inner\ndef u : MacroM Syntax := `(d| abc)\n",
        );
        assert!(o[3].starts_with("AT-PARSE inner | UserCodeRunAt"), "{o:?}");
        // a nearer namespace level with a declaration that is no parser: Lean's "unknown
        // parser", nothing evaluated
        let o = quot_outcomes(
            "import Lean\nopen Lean Parser\ndef nsP : Parser := ident\nnamespace N\ndef nsP : Nat := 0\ndef u : MacroM Syntax := `(nsP| abc)\nend N\n",
        );
        assert!(!o.iter().any(|l| l.contains("AT-PARSE")), "{o:?}");
    }

    /// The condition `quot-parser-decl` across modules (step S4k, the open point of its second
    /// instance): a description of an imported module whose value names that module's PRIVATE
    /// compiled parser is a door in the importer (`compileParserDescr` evaluates the compiled
    /// constant whatever its visibility, `Lean/Parser/Extension.lean:268-313`), and a
    /// description of the same module over a toolchain parser is not.
    #[test]
    fn quot_parser_decl_through_an_imported_private_parser() {
        use crate::frontend::layered::{Layered, ModuleSource};
        let summary_of = |text: &str| {
            let frontend = Frontend::toolchain().expect("shipped data");
            let mut config = FileConfig::plain("Dq/A.lean");
            config.main_module = Name::dotted("Dq.A");
            crate::frontend::summary::ModuleSummary::of_run(&frontend.parse_file(text, &config))
        };
        let importer = |summary: crate::frontend::summary::ModuleSummary| {
            let toolchain = crate::frontend::toolchain::Toolchain::shipped().expect("shipped data");
            let source: std::sync::Arc<dyn ModuleSource> =
                std::sync::Arc::new(Layered::new(toolchain, vec![summary]).expect("the summary"));
            quot_outcomes_of(
                &Frontend::new(source),
                "import Dq.A\nopen Lean\ndef u : MacroM Syntax := `(dqD| abc)\ndef v := 1\n",
            )
        };
        let private_inner = summary_of(
            "import Lean\nopen Lean Parser\nprivate def inner : Parser := ident\ndef dqD : ParserDescr := ParserDescr.parser ``inner\n",
        );
        let o = importer(private_inner);
        assert!(o[1].starts_with("AT-PARSE "), "{o:?}");
        assert!(o[1].contains("_private") && o[1].contains("inner"), "{o:?}");
        let toolchain_inner = summary_of(
            "import Lean\nopen Lean Parser\ndef dqD : ParserDescr := ParserDescr.parser ``Lean.Parser.ident\n",
        );
        let o = importer(toolchain_inner);
        assert!(!o.iter().any(|l| l.contains("AT-PARSE")), "{o:?}");
        // Step S4l, entry 6 (finding B-F4): a dependency the constant table lacks, declared by
        // the module (no written type, `@Parser`): undecided, so the description is a door.
        for inner in ["def inner := ident", "def inner : @Parser := ident"] {
            let undecided = summary_of(&format!(
                "import Lean\nopen Lean Parser\n{inner}\ndef dqD : ParserDescr := ParserDescr.parser ``inner\n"
            ));
            let o = importer(undecided);
            assert!(o[1].starts_with("AT-PARSE "), "{inner}: {o:?}");
        }
    }

    /// The planted fault `QuotParserDeclIgnored` (step S4k): the command whose parse evaluated
    /// a user parser constant is no longer marked, and nothing after it is a gap.
    #[cfg(feature = "instrument-faults")]
    #[test]
    fn planted_quot_parser_decl_ignored_is_caught() {
        let frontend = Frontend::toolchain()
            .expect("shipped data")
            .with_fault(crate::frontend::FrontendFault::QuotParserDeclIgnored);
        let o = quot_outcomes_of(
            &frontend,
            "import Lean\nopen Lean Parser\ndef myp : Parser := ident\ndef u : MacroM Syntax := `(myp| abc)\ndef v := 1\n",
        );
        assert!(!o.iter().any(|l| l.contains("AT-PARSE")), "{o:?}");
    }

    /// The `by` defaults a summary records (`auto_tactic_kinds`): `decide`'s row is conditional
    /// on its configuration, so a plain `by decide` default (Plausible's `oneOf`, `Gen.lean`
    /// line 229) is not recorded and `decide +native` is.
    #[test]
    fn auto_tactic_kinds_apply_the_decide_test() {
        let kinds = |text: &str| -> Vec<String> {
            let frontend = crate::frontend::Frontend::toolchain().expect("shipped data");
            let mut config = crate::frontend::FileConfig::plain("M.lean");
            config.main_module = Name::mk_simple("M");
            let run = frontend.parse_file(text, &config);
            crate::frontend::summary::ModuleSummary::of_run(&run)
                .auto_tactic_kinds
                .unwrap_or_default()
                .iter()
                .map(ToString::to_string)
                .collect()
        };
        let decide = "Lean.Parser.Tactic.decide".to_owned();
        let plain = kinds("def f (n : Nat) (h : 0 < 1 := by decide) : Nat := n\n");
        assert!(!plain.contains(&decide), "{plain:?}");
        let native = kinds("def f (n : Nat) (h : 0 < 1 := by decide +native) : Nat := n\n");
        assert!(native.contains(&decide), "{native:?}");
    }

    #[test]
    fn door_kinds_of_trees() {
        assert_eq!(first_door("theorem t : True := trivial\n"), None);
        assert_eq!(
            first_door("example : 1 = 1 := by native_decide\n").as_deref(),
            Some("Lean.Parser.Tactic.nativeDecide")
        );
        assert_eq!(
            first_door("#eval 1\n").as_deref(),
            Some("Lean.Parser.Command.eval")
        );
        // `decide`: a door only when the configuration may select `native`.
        assert_eq!(first_door("example : 1 = 1 := by decide\n"), None);
        assert_eq!(first_door("example : 1 = 1 := by decide -native\n"), None);
        assert_eq!(first_door("example : 1 = 1 := by decide +kernel\n"), None);
        assert_eq!(
            first_door("example : 1 = 1 := by decide (native := false)\n"),
            None
        );
        for c in [
            "+native",
            "+«native»",
            "(native := true)",
            "(native := b)",
            "(config := {})",
        ] {
            assert_eq!(
                first_door(&format!("example : 1 = 1 := by decide {c}\n")).as_deref(),
                Some("Lean.Parser.Tactic.decide"),
                "{c}"
            );
        }
        // A Verso docstring body: the port's parser builds the node where `doc.verso` is true
        // at the docstring (`Lean/DocString/Parser.lean:2248-2283`), as Lean's does.
        assert_eq!(first_door("/-- a -/ def x := 1\n"), None);
        assert_eq!(
            first_door("set_option doc.verso true\n/-- a -/ def x := 1\n").as_deref(),
            Some("Lean.Parser.Command.versoCommentBody")
        );
        // The right side of a template rule (K1/K2): searched inside its quotation.
        let rhs = |text: &str| {
            parse(text)
                .iter()
                .filter_map(rule_right_sides)
                .flatten()
                .find_map(rule_rhs_door)
                .map(|k| k.to_string())
        };
        assert_eq!(
            rhs("macro_rules | `(tactic| trivial) => `(tactic| decide +native)\n").as_deref(),
            Some("Lean.Parser.Tactic.decide")
        );
        assert_eq!(
            rhs("macro_rules | `(tactic| trivial) => `(tactic| decide)\n"),
            None
        );
        // `binder_predicate`'s right side is a `macro_rules` right side (finding R2A-F1).
        assert_eq!(
            rhs("binder_predicate x \" >>> \" y:term => `($x > $y ∧ (by native_decide : True))\n")
                .as_deref(),
            Some("Lean.Parser.Tactic.nativeDecide")
        );
        // A door on the left side only: the rule rewrites it away.
        assert_eq!(
            rhs("macro_rules | `(tactic| native_decide) => `(tactic| rfl)\n"),
            None
        );
        assert_eq!(
            rhs("notation \"nd\" => (by native_decide : 1 = 1)\n").as_deref(),
            Some("Lean.Parser.Tactic.nativeDecide")
        );
        assert_eq!(rhs("notation \"one\" => (1 : Nat)\n"), None);
        assert_eq!(
            rhs("macro \"t\" : tactic => `(tactic| native_decide)\n").as_deref(),
            Some("Lean.Parser.Tactic.nativeDecide")
        );
        // The content of a quotation is data at its command.
        assert_eq!(
            first_door("macro \"t\" : tactic => `(tactic| native_decide)\n"),
            None
        );
    }

    /// A `decide` node whose second child is not an `optConfig` node of the expected shape (an
    /// application, an identifier, an atom) may select `native`: the test cannot read it, so it
    /// is a door (C).
    #[test]
    fn decide_with_another_second_child_is_a_door() {
        let decide = Name::dotted("Lean.Parser.Tactic.decide");
        for second in [
            Syntax::mk_node(Name::dotted("Lean.Parser.Term.app"), vec![]),
            Syntax::mk_ident(Name::mk_simple("native")),
            Syntax::mk_atom("+native"),
            Syntax::mk_node(
                Name::dotted("Lean.Parser.Tactic.optConfig"),
                vec![Syntax::mk_null_node(vec![Syntax::mk_node(
                    Name::dotted("Lean.Parser.Term.app"),
                    vec![],
                )])],
            ),
        ] {
            let node = Syntax::mk_node(decide.clone(), vec![Syntax::mk_atom("decide"), second]);
            assert!(decide_may_run_native(&node), "{node:?}");
            assert_eq!(door_kind_in(&node), Some(decide.clone()), "{node:?}");
        }
        // The control: an empty `optConfig` is no door.
        let node = Syntax::mk_node(
            decide.clone(),
            vec![
                Syntax::mk_atom("decide"),
                Syntax::mk_node(
                    Name::dotted("Lean.Parser.Tactic.optConfig"),
                    vec![Syntax::mk_null_node(vec![])],
                ),
            ],
        );
        assert!(!decide_may_run_native(&node));
    }

    /// A summary of a module outside the toolchain over `Init`, with the facts rule E reads set
    /// to "none" and one theorem `My.c`.
    fn recorded_summary() -> crate::frontend::summary::ModuleSummary {
        use crate::frontend::summary::{ModuleSummary, SummaryDecl, SummaryImport};
        let mut s = ModuleSummary::new(Name::dotted("My.Base"), false);
        s.imports.push(SummaryImport::plain(Name::dotted("Init")));
        s.namespaces.push(Name::dotted("My"));
        s.decls.push(SummaryDecl {
            name: Name::dotted("My.c"),
            protected: false,
            exported: true,
        });
        s.command_rules = Some(Vec::new());
        s.user_code = Some(Vec::new());
        s.auto_tactic_kinds = Some(Vec::new());
        s.simprocs = Some(Vec::new());
        s.text_eval_hatches = Some(Vec::new());
        s
    }

    /// The first gap of a file over one summary.
    fn gap_over(
        summary: crate::frontend::summary::ModuleSummary,
        text: &str,
    ) -> Option<crate::frontend::StateGap> {
        use crate::frontend::layered::{Layered, ModuleSource};
        let toolchain = crate::frontend::toolchain::Toolchain::shipped().expect("shipped data");
        let source: std::sync::Arc<dyn ModuleSource> =
            std::sync::Arc::new(Layered::new(toolchain, vec![summary]).expect("the summary"));
        let out = Frontend::new(source).parse_file(text, &FileConfig::plain("U.lean"));
        out.commands
            .last()
            .map_or(&out.header.after, |c| &c.after)
            .unknown
            .clone()
    }

    /// A summary outside the toolchain that does not record `user_code`, `auto_tactic_kinds` or
    /// `text_eval_hatches` leaves every importer's header the gap `UserCodeNotRecorded` (step S4i's staged patch,
    /// applied in S4j); with both recorded as empty the importer is known.
    #[test]
    fn unrecorded_rule_e_facts_are_a_header_gap() {
        use crate::frontend::StateGapCause;
        let text = "import My.Base\nopen My\n";
        assert_eq!(gap_over(recorded_summary(), text), None);
        // 2: `text_eval_hatches` (finding R2A-N1 of the second review).
        for unrecorded in [0, 1, 2] {
            let mut s = recorded_summary();
            match unrecorded {
                0 => s.user_code = None,
                1 => s.auto_tactic_kinds = None,
                _ => s.text_eval_hatches = None,
            }
            let gap = gap_over(s, text).expect("a gap");
            assert_eq!(gap.command_index, None);
            assert_eq!(
                gap.cause,
                StateGapCause::UserCodeNotRecorded {
                    module: Name::dotted("My.Base")
                }
            );
        }
    }

    /// `attribute [simp] c` on a constant of an import outside the toolchain: an `R-if-simproc`
    /// row, a registration when that import does not record its simprocs (the port cannot
    /// tell), none when every such import records none (the toolchain's own summaries, which
    /// record no simprocs, are not asked).
    #[test]
    fn simp_on_an_imported_constant_asks_the_non_toolchain_summaries() {
        use crate::frontend::summary::UserCodeEntry;
        use crate::frontend::StateGapCause;
        let text = "import My.Base\nattribute [simp] My.c\n";
        assert_eq!(gap_over(recorded_summary(), text), None);
        let mut s = recorded_summary();
        s.simprocs = None;
        let gap = gap_over(s, text).expect("a gap");
        assert_eq!(gap.command_index, Some(0));
        match gap.cause {
            StateGapCause::UserCodeInForce {
                entry: UserCodeEntry::Attribute { attr, .. },
            } => assert_eq!(attr, Name::mk_simple("simp")),
            other => panic!("{other:?}"),
        }
    }
}
