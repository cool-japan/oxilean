//! **The initializers a module gives its importers** (step S4f, entry 1 (d); step S4h, entry 1):
//! which `[init]` declarations of a file run code in the files that import it, code the port
//! does not follow, and which functions they store for Lean to run later.
//!
//! Lean runs the `[init]` declarations of every imported module when it imports them
//! (`runInitAttrs`, `Lean/Compiler/InitAttr.lean`, lines 236-242, with
//! `enableInitializersExecution`, `Lean/Elab/Frontend.lean`, line 333): `runInitAttrForMod`
//! (lines 196-233) evaluates the entries of `regularInitAttr` (the attribute `init`, registered
//! with `runAfterImport := true`, line 112), skipping a declaration for run time only when
//! `initRuntime` is false (lines 195, 225-226: the rule [`super::alias::alias_in_force`] ports).
//! The entries of `builtinInitAttr` (`builtin_init`, `runAfterImport := false`, line 121) are
//! never run there: a `builtin_initialize` runs only in a binary its module is compiled into.
//! In the defining file itself no initializer runs (`elabInitialize`, `Lean/Elab/Declaration.lean`,
//! lines 360-387, only declares; real Lean, probe `doors2` line 5 of the user-code decision).
//!
//! An initializer is `IO` code the user wrote: it can register parser aliases
//! (`Parser.registerAlias`, `Lean/Parser/Extension.lean`, lines 187-191, 241-245), whose table
//! the parser extension of the importer reads after the initializers ran (`ParserExtension.mkInitial`,
//! lines 401-407), and other process-wide tables. The port follows exactly one form, the
//! `register_parser_alias` items of an `initialize` block (`command::pdef::alias`, recorded as
//! [`super::summary::SummaryAlias`]), and takes a call of a closed set of toolchain
//! registrations (the private table `CLOSED`) for one that adds nothing the parser reads **when it runs**; every
//! other `[init]` declaration is recorded in the module's summary as the entry
//! [`UserCodeEntry::Initializer`], and an importer in which it runs is the named gap
//! [`super::StateGapCause::UserCodeInForce`] (real Lean on `ImpR.InitAlias`, whose `initialize`
//! calls `Parser.registerAlias` itself: the alias is in force in `u_init_alias`,
//! `tests/frontend_imported_rules_lean.rs`).
//!
//! **Stored functions** (step S4h, entry 1; findings B4, A8, A9 of the user-code decision). A
//! registration of the closed set stores the functions it is given, and Lean runs them later:
//! an extension's `addImportedFn` at the import of every importer, its `addEntryFn` when an entry
//! is added, a scoped extension's `addEntry` at the import, at every `open` / `namespace` of the
//! entry's namespace and when an entry is added, an attribute's `add` (and a parametric
//! attribute's `getParam`, `afterSet`) where the attribute is applied, its `erase` at
//! `attribute [-a]` (the run time of every function-typed parameter and field is in the private table `CLOSED`,
//! each with its Lean source). Each such argument is a registration of user code in force from
//! the import on: the entry [`UserCodeEntry::StoredFunction`]; a call of a `reg` row of the door
//! table that `CLOSED` does not describe is such an entry too (step S4l, finding A4: before S4l
//! it was only an `Initializer` entry, which a measured answer lifted; since step S4m no answer
//! lifts any entry, and the stored function names the cause more precisely than the
//! initializer's entry that always comes with it). Real Lean showed
//! all three run times changing what the importer parses: `use_simple` (an `addImportedFn`),
//! `c_use` (a scoped `addEntry` run at `open`), `r8_erase` (an `erase`).
//!
//! The classification of an argument (also a field of a structure-instance argument, and the
//! value of a pure `let` local the argument names), by what the parameter's type in Lean's
//! source is:
//! * a **function-typed** parameter or field: any value given is a stored function, except the
//!   parameter's own default in Lean's source when that default is a constant (`none` for the
//!   `Option`-typed ones);
//! * a **data** parameter or field (a type that is not a function type, or a type parameter the
//!   toolchain never applies): evaluated when the initializer runs; it is data when it runs no
//!   code but the toolchain's own (literals, name literals, strings, structure instances, lists
//!   and arrays of data, identifiers that resolve to toolchain constants, applications of them,
//!   a `.c` of the parameter's toolchain type); a `fun` or a `·` section given whole is a stored
//!   function (the toolchain never runs it, but the user code that reads it may); anything else
//!   (a `←`, a nested `do`, a `fun` inside the value, an identifier that resolves to a constant
//!   outside the toolchain or to none) is code that runs at the import, and the block is an
//!   initializer outside the closed set;
//! * an argument the table has no parameter for, a field it does not list, a structure-typed
//!   argument that is not a structure instance: not classified, counted as a stored function
//!   that runs at any time.
//!
//! In the declaring file nothing of this runs: its `initialize` is not run there, so the
//! attribute or extension it registers does not exist in that file, and no `add`, `erase`,
//! `addEntryFn`, `getParam` or `addImportedFn` of it can run there (an application of the
//! attribute in the same file is Lean's "unknown attribute" error). The entries are recorded for
//! the importers only.

use crate::frontend::summary::{CodeRunTime, UserCodeEntry};
use crate::name::Name;
use crate::syntax::Syntax;
use std::sync::OnceLock;

struct Kinds {
    initialize: Name,
    register_parser_alias: Name,
    do_seq_indent: Name,
    do_seq_bracketed: Name,
    do_seq_item: Name,
    do_expr: Name,
    do_let: Name,
    attr_instance: Name,
    attr_simple: Name,
    app: Name,
    named_argument: Name,
    struct_inst: Name,
    struct_inst_field: Name,
    struct_inst_field_def: Name,
    struct_inst_lval: Name,
    paren: Name,
    type_ascription: Name,
    dot_ident: Name,
    fun: Name,
    cdot: Name,
    nested_action: Name,
    term_do: Name,
}

fn kinds() -> &'static Kinds {
    static CELL: OnceLock<Kinds> = OnceLock::new();
    CELL.get_or_init(|| Kinds {
        initialize: Name::dotted("Lean.Parser.Command.initialize"),
        // `Lean/Parser/Extra.lean`, line 329 (`mkNameFromParserSyntax`).
        register_parser_alias: Name::from_display(
            "Lean.«termRegister_parser_alias(Kind:=_)______»",
        )
        .unwrap_or_else(|_| Name::anonymous()),
        do_seq_indent: Name::dotted("Lean.Parser.Term.doSeqIndent"),
        do_seq_bracketed: Name::dotted("Lean.Parser.Term.doSeqBracketed"),
        do_seq_item: Name::dotted("Lean.Parser.Term.doSeqItem"),
        do_expr: Name::dotted("Lean.Parser.Term.doExpr"),
        do_let: Name::dotted("Lean.Parser.Term.doLet"),
        attr_instance: Name::dotted("Lean.Parser.Term.attrInstance"),
        attr_simple: Name::dotted("Lean.Parser.Attr.simple"),
        app: Name::dotted("Lean.Parser.Term.app"),
        named_argument: Name::dotted("Lean.Parser.Term.namedArgument"),
        struct_inst: Name::dotted("Lean.Parser.Term.structInst"),
        struct_inst_field: Name::dotted("Lean.Parser.Term.structInstField"),
        struct_inst_field_def: Name::dotted("Lean.Parser.Term.structInstFieldDef"),
        struct_inst_lval: Name::dotted("Lean.Parser.Term.structInstLVal"),
        paren: Name::dotted("Lean.Parser.Term.paren"),
        type_ascription: Name::dotted("Lean.Parser.Term.typeAscription"),
        dot_ident: Name::dotted("Lean.Parser.Term.dotIdent"),
        fun: Name::dotted("Lean.Parser.Term.fun"),
        cdot: Name::dotted("Lean.Parser.Term.cdot"),
        nested_action: Name::dotted("Lean.Parser.Term.nestedAction"),
        term_do: Name::dotted("Lean.Parser.Term.do"),
    })
}

/// The items of a `doSeq`.
fn do_items(seq: &Syntax) -> Option<&[Syntax]> {
    let k = kinds();
    if seq.is_of_kind(&k.do_seq_indent) {
        Some(seq.get_arg(0).get_args())
    } else if seq.is_of_kind(&k.do_seq_bracketed) {
        Some(seq.get_arg(1).get_args())
    } else {
        None
    }
}

/// Whether a `doSeqItem` is a `register_parser_alias` term and nothing else (the form
/// `command::pdef::alias` follows).
fn is_alias_item(item: &Syntax) -> bool {
    let k = kinds();
    item.is_of_kind(&k.do_seq_item)
        && item.get_arg(0).is_of_kind(&k.do_expr)
        && item
            .get_arg(0)
            .get_arg(0)
            .is_of_kind(&k.register_parser_alias)
}

/// Whether the tree holds an attribute instance `init` (`@[init]`, `@[init f]`, `attribute
/// [init] …`): a declaration of `regularInitAttr`.
fn has_init_attribute(stx: &Syntax) -> bool {
    let k = kinds();
    if stx.is_of_kind(&k.attr_instance) {
        // `attrInstance := attrKind attr`; `Attr.simple := ident (priority <|> ident)?`. Lean
        // erases the macro scopes of the name (`Lean/Elab/Attributes.lean`, line 60; step S4w,
        // part B, entry S4w-61).
        let attr = stx.get_arg(1);
        if attr.is_of_kind(&k.attr_simple)
            && attr.get_arg(0).get_id().erase_macro_scopes() == Name::mk_simple("init")
        {
            return true;
        }
    }
    stx.get_args().iter().any(has_init_attribute)
}

/// What a parameter or a structure field of a closed-set registration holds (its type in Lean's
/// source).
#[derive(Clone, Copy)]
enum Slot {
    /// A value that is not a function the toolchain runs; `Some(t)` names its toolchain type
    /// (a `.c` given for it is the constant `t.c`).
    Data(Option<&'static str>),
    /// A function Lean stores and runs at the given times; `Some(c)` is the parameter's
    /// default in Lean's source when it is a constant (giving it stores nothing).
    Func(&'static [CodeRunTime], Option<&'static str>),
    /// A structure of the listed fields.
    Struct(&'static [Param]),
}

/// A parameter (or field) by name.
type Param = (&'static str, Slot);

use CodeRunTime::{Any, Apply, Erase, Export, Import, OpenNamespace};

const D: Slot = Slot::Data(None);
const APP_TIME: Slot = Slot::Data(Some("Lean.AttributeApplicationTime"));
const ASYNC_MODE: Slot = Slot::Data(Some("Lean.EnvExtension.AsyncMode"));

/// `AttributeImpl` (`Lean/Attributes.lean`, lines 23-28 `AttributeImplCore`, 53-64): `add` runs
/// where the attribute is applied (`@[a]`, `attribute [a]`), `erase` at `attribute [-a]`
/// (`Attribute.erase`, lines 555-557).
const ATTRIBUTE_IMPL: &[Param] = &[
    ("ref", D),
    ("name", D),
    ("descr", D),
    ("applicationTime", APP_TIME),
    ("add", Slot::Func(&[Apply], None)),
    ("erase", Slot::Func(&[Erase], None)),
];

/// `ParametricAttributeImpl` (`Lean/Attributes.lean`, lines 263-275): its `add` (lines 300-311)
/// runs `getParam` and `afterSet` where the attribute is applied; `filterExport` when the
/// module's entries are exported (`registerParametricAttributeExt`, lines 277-295).
const PARAMETRIC_ATTRIBUTE_IMPL: &[Param] = &[
    ("ref", D),
    ("name", D),
    ("descr", D),
    ("applicationTime", APP_TIME),
    ("getParam", Slot::Func(&[Apply], None)),
    ("afterSet", Slot::Func(&[Apply], None)),
    ("preserveOrder", D),
    ("filterExport", Slot::Func(&[Export], None)),
];

/// `SimplePersistentEnvExtensionDescr` (`Lean/EnvExtension.lean`, lines 22-31), stored by
/// `registerSimplePersistentEnvExtension` (lines 47-60): `addImportedFn` runs at the import (and
/// for `mkInitial`), `addEntryFn` when an entry is added, `toArrayFn` and `exportEntriesFnEx?`
/// at the export, `replay?` when constants of another branch are replayed.
const SIMPLE_PERSISTENT_DESCR: &[Param] = &[
    ("name", D),
    ("addEntryFn", Slot::Func(&[Apply], None)),
    ("addImportedFn", Slot::Func(&[Import], None)),
    ("toArrayFn", Slot::Func(&[Export], None)),
    (
        "exportEntriesFnEx?",
        Slot::Func(&[Export], Some("Option.none")),
    ),
    ("asyncMode", ASYNC_MODE),
    ("replay?", Slot::Func(&[Any], Some("Option.none"))),
    ("logWrites", D),
];

/// `SimpleScopedEnvExtension.Descr` (`Lean/ScopedEnvExtension.lean`, lines 353-366), stored by
/// `registerSimpleScopedEnvExtension` (lines 371-385): `addEntry` runs for imported entries,
/// at `open` / `namespace` of an entry's namespace (`activateScoped`, lines 305-315, 347-349)
/// and when an entry is added (lines 263-264, 289).
const SIMPLE_SCOPED_DESCR: &[Param] = &[
    ("name", D),
    (
        "addEntry",
        Slot::Func(&[Import, OpenNamespace, Apply], None),
    ),
    ("addImportedEntry", Slot::Func(&[Import], None)),
    ("initial", D),
    ("finalizeImport", Slot::Func(&[Import], None)),
    ("exportEntry?", Slot::Func(&[Export], None)),
    ("trackGen", D),
    ("logWrites", D),
    ("entryDecl?", Slot::Func(&[Apply], Some("Option.none"))),
    ("importGlobals", Slot::Func(&[Import], None)),
];

/// `Lean.Option.Decl` (`Lean/Data/Options.lean`, lines 192-195): data only (`defValue` has a
/// `KVMap.Value` instance, `Lean.Option.register`, line 221).
const OPTION_DECL: &[Param] = &[("defValue", D), ("descr", D), ("deprecation?", D)];

/// The toolchain functions an initializer may call without leaving the port's state unknown in
/// the importers **when the initializer runs**: their Lean source shows that they only add to
/// tables the driver's state does not hold (trace options, the attribute table, environment
/// extensions, a fresh reference), and their explicit parameters in Lean's order, each with
/// what it holds ([`Slot`]): the functions they store are entries of user code in force.
///
/// * `Lean.registerTraceClass`: `Lean/Util/Trace.lean`, lines 383-392 (`registerOption` of
///   `trace.<name>`, `inheritedTraceOptions`).
/// * `Lean.registerBuiltinAttribute`: `Lean/Attributes.lean`, lines 69-74 (`attributeMapRef`);
///   its `AttributeImpl` stores `add` and `erase`.
/// * `Lean.registerTagAttribute`: lines 212-245 (`validate` runs in `add`);
///   `Lean.registerParametricAttribute`: lines 336-338 (a persistent extension and
///   `registerBuiltinAttribute`; `getParam`, `afterSet`, `filterExport`).
/// * `Lean.registerSimplePersistentEnvExtension`: `Lean/EnvExtension.lean`, lines 47-60;
///   `Lean.mkTagDeclarationExtension` (lines 208-220, no function parameter) and
///   `Lean.mkMapDeclarationExtension` (lines 255-275, `exportEntriesFn`).
/// * `Lean.registerSimpleScopedEnvExtension`: `Lean/ScopedEnvExtension.lean`, lines 371-385.
/// * `IO.mkRef` (`Init/System/IO.lean`, line 1829): a new reference.
/// * `Lean.Option.register`: `Lean/Data/Options.lean`, lines 221-229 (`registerOption` of a
///   declaration built from its arguments; `registerOption`, lines 117-124, inserts it into
///   `optionDeclsRef`, which `set_option` and `getOptionDecl` read: the driver's state holds no
///   option declarations, it accepts every `set_option`), step S4g (the expansion of
///   `register_option`, [`super::toolchain_macros`]).
/// * `Lean.Linter.registerSet`: `Lean/Linter/Sets.lean`, lines 22-30 (`registerOption` of a
///   declaration built from its arguments, as above, and a pure result), step S4g (the expansion
///   of `register_linter_set`). Its default argument `ref := by exact decl_name%` is elaborated
///   where the initializer is written, not run at import.
const CLOSED: &[(&str, &[Param])] = &[
    (
        "Lean.registerTraceClass",
        &[("traceClassName", D), ("inherited", D), ("ref", D)],
    ),
    (
        "Lean.registerBuiltinAttribute",
        &[("attr", Slot::Struct(ATTRIBUTE_IMPL))],
    ),
    (
        "Lean.registerTagAttribute",
        &[
            ("name", D),
            ("descr", D),
            ("validate", Slot::Func(&[Apply], None)),
            ("ref", D),
            ("applicationTime", APP_TIME),
            ("asyncMode", ASYNC_MODE),
            ("logWrites", D),
        ],
    ),
    (
        "Lean.registerParametricAttribute",
        &[("impl", Slot::Struct(PARAMETRIC_ATTRIBUTE_IMPL))],
    ),
    (
        "Lean.registerSimplePersistentEnvExtension",
        &[("descr", Slot::Struct(SIMPLE_PERSISTENT_DESCR))],
    ),
    (
        "Lean.mkTagDeclarationExtension",
        &[("name", D), ("asyncMode", ASYNC_MODE), ("logWrites", D)],
    ),
    (
        "Lean.mkMapDeclarationExtension",
        &[
            ("name", D),
            ("asyncMode", ASYNC_MODE),
            ("logWrites", D),
            ("exportEntriesFn", Slot::Func(&[Export], None)),
        ],
    ),
    (
        "Lean.registerSimpleScopedEnvExtension",
        &[("descr", Slot::Struct(SIMPLE_SCOPED_DESCR))],
    ),
    ("IO.mkRef", &[("a", D)]),
    (
        "Lean.Option.register",
        &[("name", D), ("decl", Slot::Struct(OPTION_DECL)), ("ref", D)],
    ),
    ("Lean.Linter.registerSet", &[("setName", D), ("ref", D)]),
];

/// How [`opaque_initializer_in`] reads identifiers: `resolve` is `resolveGlobalName` in the
/// command's scope (the constant, when exactly one without field accesses), `is_toolchain`
/// whether a constant belongs to the toolchain.
pub(crate) struct Resolution<'r> {
    pub(crate) resolve: &'r dyn Fn(&Name) -> Option<Name>,
    pub(crate) is_toolchain: &'r dyn Fn(&Name) -> bool,
    /// Whether a `let x := e` item with a pure `e` is followed ([`is_closed_item`]); `false`
    /// only under the planted fault `InitializerLetsAsCode`.
    pub(crate) pure_lets: bool,
    /// Whether stored functions are looked for (step S4h); `false` only under the planted fault
    /// `StoredCodeUnchecked`, which takes every argument without `←` or `do` for data, as step
    /// S4f did (an unresolved identifier and a `fun` included).
    pub(crate) check_stored: bool,
    /// Whether calls of `reg` rows outside [`CLOSED`] are looked for (step S4l, entry 3 (a));
    /// `false` only under the planted fault `RegRowCallsIgnored`.
    pub(crate) reg_rows: bool,
}

/// The findings of one `[init]` command: `opaque` when it runs code at the import that the port
/// does not follow, `stored` the functions its closed-set registrations store.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct InitFindings {
    pub(crate) opaque: Option<String>,
    pub(crate) stored: Vec<(Name, Name, Vec<CodeRunTime>)>,
    /// The attributes its closed-set attribute registrations register ([`ATTRIBUTE_REGISTRATIONS`]),
    /// in the order of the text: the `name` given as a name literal (`` `a ``), also through a
    /// pure `let` local; a name the port does not read as a literal is not listed (step S4i,
    /// decision D4.1).
    pub(crate) attributes: Vec<Name>,
}

/// The registrations of [`CLOSED`] that register an attribute, and the parameter or field
/// that names it: `registerBuiltinAttribute` (`AttributeImpl.name`, `Lean/Attributes.lean`,
/// lines 50-58 and 69-74), `registerTagAttribute` (its `name`, lines 212-245),
/// `registerParametricAttribute` (`ParametricAttributeImpl.name`, lines 263-275 and 336-338).
const ATTRIBUTE_REGISTRATIONS: &[&str] = &[
    "Lean.registerBuiltinAttribute",
    "Lean.registerTagAttribute",
    "Lean.registerParametricAttribute",
];

impl InitFindings {
    /// The entries of user code, for the module `module`: the initializer first, then the
    /// stored functions in the order of the text.
    pub(crate) fn entries(&self, module: &Name) -> Vec<UserCodeEntry> {
        let mut out = Vec::new();
        if let Some(why) = &self.opaque {
            out.push(UserCodeEntry::Initializer {
                module: module.clone(),
                why: why.clone(),
            });
        }
        for (registration, field, runs) in &self.stored {
            out.push(UserCodeEntry::StoredFunction {
                module: module.clone(),
                registration: registration.clone(),
                field: field.clone(),
                runs: runs.clone(),
            });
        }
        out
    }
}

/// The pure `let` locals of the block before the item being read (latest last).
type Locals<'s> = Vec<(Name, &'s Syntax)>;

/// The reading of one block.
struct Reader<'r, 's> {
    r: &'r Resolution<'r>,
    locals: Locals<'s>,
    stored: Vec<(Name, Name, Vec<CodeRunTime>)>,
    attributes: Vec<Name>,
}

/// A value of a data slot: data, a function given whole, or code run at the import.
#[derive(PartialEq, Eq)]
enum DataValue {
    Data,
    Function,
    Code,
}

const MAX_LOCAL_DEPTH: usize = 32;

impl<'s> Reader<'_, 's> {
    fn local(&self, id: &Name) -> Option<&'s Syntax> {
        self.locals
            .iter()
            .rev()
            .find(|(n, _)| n == id)
            .map(|(_, v)| *v)
    }

    fn toolchain_safe(&self, c: &Name) -> bool {
        (self.r.is_toolchain)(c)
            && !c
                .components()
                .iter()
                .any(|x| matches!(x, crate::name::NameComponent::Str(s) if s.starts_with("unsafe")))
    }

    /// The constant an identifier resolves to, its local value, or neither.
    fn resolve(&self, t: &'s Syntax) -> Resolved<'s> {
        if let Some(v) = self.local(t.get_id()) {
            return Resolved::Local(v);
        }
        let pre = preresolved_decls(t);
        if !pre.is_empty() {
            return match pre.as_slice() {
                [(c, projs)] if projs.is_empty() => Resolved::Const(c.clone()),
                _ => Resolved::Consts(pre.into_iter().map(|(c, _)| c).collect()),
            };
        }
        match (self.r.resolve)(t.get_id()) {
            Some(c) => Resolved::Const(c),
            None => Resolved::None,
        }
    }

    /// Whether evaluating `t` (a value of a data slot) runs no code but the toolchain's pure
    /// functions: no `←`, no nested `do`, no `fun` or `·` inside it, every identifier a local
    /// of data or a constant of the toolchain that is not `unsafe…` (the field names of a
    /// structure instance and of named arguments are not evaluated), a `.c` a constant of the
    /// slot's toolchain type. A `fun` or `·` section given whole (`nested` false) is
    /// [`DataValue::Function`]. `hops` counts the locals followed.
    fn data_value(&self, t: &'s Syntax, ty: Option<&str>, nested: bool, hops: usize) -> DataValue {
        let k = kinds();
        if hops > MAX_LOCAL_DEPTH {
            return DataValue::Code;
        }
        if t.is_ident() {
            return match self.resolve(t) {
                Resolved::Local(v) => self.data_value(v, ty, nested, hops + 1),
                Resolved::Const(c) if self.toolchain_safe(&c) => DataValue::Data,
                Resolved::Consts(cs) if cs.iter().all(|c| self.toolchain_safe(c)) => {
                    DataValue::Data
                }
                Resolved::None if !self.r.check_stored => DataValue::Data,
                _ => DataValue::Code,
            };
        }
        if t.is_of_kind(&k.fun) || t.is_of_kind(&k.cdot) {
            return if !self.r.check_stored {
                DataValue::Data
            } else if nested {
                DataValue::Code
            } else {
                DataValue::Function
            };
        }
        if t.is_of_kind(&k.nested_action) || t.is_of_kind(&k.term_do) {
            return DataValue::Code;
        }
        if t.is_of_kind(&k.struct_inst_lval) {
            return DataValue::Data;
        }
        if t.is_of_kind(&k.dot_ident) {
            let c = ty.map(|ty| Name::dotted(ty).append(t.get_arg(1).get_id()));
            return match c {
                Some(c) if self.toolchain_safe(&c) => DataValue::Data,
                _ if !self.r.check_stored => DataValue::Data,
                _ => DataValue::Code,
            };
        }
        if t.is_of_kind(&k.named_argument) {
            // `(x := e)`: the name is not evaluated.
            return self.data_value(t.get_arg(3), None, true, hops);
        }
        // A paren or ascription around the whole value is still the whole value.
        if t.is_of_kind(&k.paren) || t.is_of_kind(&k.type_ascription) {
            return self.data_value(t.get_arg(1), ty, nested, hops);
        }
        if t.get_args()
            .iter()
            .all(|a| self.data_value(a, None, true, hops) == DataValue::Data)
        {
            DataValue::Data
        } else {
            DataValue::Code
        }
    }

    /// The name literal `t` denotes (`` `a.b ``, `Lean.Parser.Term.quotedName`; through
    /// parentheses, an ascription and pure `let` locals), or `None`.
    fn name_literal(&self, t: &'s Syntax, hops: usize) -> Option<Name> {
        let k = kinds();
        if hops > MAX_LOCAL_DEPTH {
            return None;
        }
        if t.is_of_kind(&k.paren) || t.is_of_kind(&k.type_ascription) {
            return self.name_literal(t.get_arg(1), hops);
        }
        if t.is_ident() {
            return match self.resolve(t) {
                Resolved::Local(v) => self.name_literal(v, hops + 1),
                _ => None,
            };
        }
        if !t.is_of_kind(&Name::dotted("Lean.Parser.Term.quotedName")) {
            return None;
        }
        let text = match t.get_arg(0).get_arg(0) {
            Syntax::Atom(a) => a.val.to_string(),
            _ => return None,
        };
        text.strip_prefix('`')
            .and_then(|b| Name::from_display(b).ok())
    }

    fn store(&mut self, registration: &Name, field: &str, runs: &[CodeRunTime]) {
        self.stored
            .push((registration.clone(), Name::mk_simple(field), runs.to_vec()));
    }

    /// Reads the value `v` given for `slot` (named `field`) of `registration`; `false` when it
    /// runs code at the import.
    fn slot(
        &mut self,
        registration: &Name,
        field: &str,
        slot: Slot,
        v: &'s Syntax,
        depth: usize,
    ) -> bool {
        let k = kinds();
        if depth > MAX_LOCAL_DEPTH {
            self.store(registration, field, &[Any]);
            return true;
        }
        // The attribute an attribute registration names (step S4i, D4.1).
        if field == "name"
            && ATTRIBUTE_REGISTRATIONS
                .iter()
                .any(|r| *registration == Name::dotted(r))
        {
            if let Some(attr) = self.name_literal(v, 0) {
                self.attributes.push(attr);
            }
        }
        match slot {
            Slot::Data(ty) => match self.data_value(v, ty, false, 0) {
                DataValue::Data => true,
                DataValue::Function => {
                    self.store(registration, field, &[Any]);
                    true
                }
                DataValue::Code => false,
            },
            Slot::Func(_, _) if !self.r.check_stored => {
                self.data_value(v, None, true, 0) == DataValue::Data
            }
            Slot::Func(runs, default) => {
                if v.is_ident() {
                    match self.resolve(v) {
                        Resolved::Local(value) => {
                            return self.slot(registration, field, slot, value, depth + 1);
                        }
                        Resolved::Const(c) if default.is_some_and(|d| c == Name::dotted(d)) => {
                            return true;
                        }
                        _ => {}
                    }
                }
                self.store(registration, field, runs);
                true
            }
            Slot::Struct(fields) => {
                let mut v = v;
                while v.is_of_kind(&k.paren) || v.is_of_kind(&k.type_ascription) {
                    v = v.get_arg(1);
                }
                if v.is_ident() {
                    if let Resolved::Local(value) = self.resolve(v) {
                        return self.slot(registration, field, slot, value, depth + 1);
                    }
                }
                // `structInst := "{ " (sepBy1 term ", " " with ")? structInstFields optEllipsis
                // (" : " term)? " }"` (`Lean/Parser/Term.lean`, lines 475-479).
                if !v.is_of_kind(&k.struct_inst) {
                    if !self.r.check_stored {
                        return self.data_value(v, None, true, 0) == DataValue::Data;
                    }
                    self.store(registration, field, &[Any]);
                    return true;
                }
                let mut closed = true;
                // `{ s with … }`: the sources are values of the same structure.
                for source in v.get_arg(1).get_arg(0).get_args() {
                    if !source.is_atom() {
                        closed &= self.slot(registration, field, slot, source, depth + 1);
                    }
                }
                for f in v.get_arg(2).get_arg(0).get_args() {
                    if f.is_of_kind(&k.struct_inst_field) {
                        closed &= self.field(registration, fields, f, depth);
                    }
                }
                closed
            }
        }
    }

    /// One field of a structure instance (`structInstField := structInstLVal (binders* type?
    /// structInstFieldDecl)?`, `Lean/Parser/Term/Basic.lean`, lines 280-298; an abbreviated
    /// field `x` is `x := x`).
    fn field(
        &mut self,
        registration: &Name,
        fields: &'static [Param],
        f: &'s Syntax,
        depth: usize,
    ) -> bool {
        let k = kinds();
        let lval = f.get_arg(0);
        let name = lval.get_arg(0);
        // `toFieldLHS` splits the identifier with `identComponents`, which erases its macro
        // scopes first (`Lean/Elab/StructInst.lean`, lines 351-360; `Lean/Syntax.lean`,
        // lines 374-377): a field a quotation wrote is named without them.
        let id = name.get_id().erase_macro_scopes();
        let simple = lval.is_of_kind(&k.struct_inst_lval)
            && name.is_ident()
            && id.get_num_parts() == 1
            && lval.get_arg(1).get_args().is_empty();
        let label = if name.is_ident() {
            id.to_string()
        } else {
            "field".to_owned()
        };
        let slot = simple
            .then(|| fields.iter().find(|(n, _)| Name::mk_simple(n) == id))
            .flatten()
            .map(|(_, s)| *s);
        let Some(slot) = slot else {
            if !self.r.check_stored {
                return true;
            }
            self.store(registration, &label, &[Any]);
            return true;
        };
        let decl = f.get_arg(1);
        if decl.get_args().is_empty() {
            // `x` alone: the value is the identifier `x`.
            return self.slot(registration, &label, slot, name, depth);
        }
        let has_binders = !decl.get_arg(0).get_args().is_empty();
        let def = decl.get_arg(2);
        if has_binders || !def.is_of_kind(&k.struct_inst_field_def) {
            // Binders or equations: the value is a function.
            if !self.r.check_stored {
                return true;
            }
            match slot {
                Slot::Func(runs, _) => self.store(registration, &label, runs),
                _ => self.store(registration, &label, &[Any]),
            }
            return true;
        }
        // `structInstFieldDef := " := " "private"? term`.
        self.slot(registration, &label, slot, def.get_arg(2), depth)
    }

    /// A term that is a call of a function of [`CLOSED`] (with its arguments read), or `None`.
    fn closed_call(&mut self, term: &'s Syntax) -> Option<bool> {
        let k = kinds();
        let (head, args) = if term.is_of_kind(&k.app) {
            (term.get_arg(0), term.get_arg(1).get_args())
        } else {
            (term, &[][..])
        };
        if !head.is_ident() {
            return None;
        }
        let c = match self.resolve(head) {
            Resolved::Const(c) => c,
            _ => return None,
        };
        let (_, params) = CLOSED.iter().find(|(n, _)| c == Name::dotted(n))?;
        // `expandArgs` (`Lean/Elab/Arg.lean`, lines 62-80): a named argument's name with its
        // macro scopes erased; a trailing `..` fills the rest with `_`.
        let named_id = |a: &Syntax| a.get_arg(1).get_id().erase_macro_scopes();
        let named: Vec<&str> = args
            .iter()
            .filter(|a| a.is_of_kind(&k.named_argument))
            .filter_map(|a| {
                params
                    .iter()
                    .find(|(p, _)| Name::mk_simple(p) == named_id(a))
                    .map(|(p, _)| *p)
            })
            .collect();
        let mut positional = params.iter().filter(|(p, _)| !named.contains(p));
        let mut closed = true;
        for (i, a) in args.iter().enumerate() {
            if a.is_of_kind(&Name::dotted("Lean.Parser.Term.ellipsis")) {
                continue;
            }
            if a.is_of_kind(&k.named_argument) {
                let id = named_id(a);
                let param = params.iter().find(|(p, _)| Name::mk_simple(p) == id);
                match param {
                    Some((p, slot)) => closed &= self.slot(&c, p, *slot, a.get_arg(3), 0),
                    None if self.r.check_stored => self.store(&c, &id.to_string(), &[Any]),
                    None => {
                        closed &= self.data_value(a.get_arg(3), None, true, 0) == DataValue::Data
                    }
                }
                continue;
            }
            match positional.next() {
                Some((p, slot)) => closed &= self.slot(&c, p, *slot, a, 0),
                None if self.r.check_stored => self.store(&c, &format!("argument {i}"), &[Any]),
                None => closed &= self.data_value(a, None, true, 0) == DataValue::Data,
            }
        }
        Some(closed)
    }

    /// Reads a `doSeqItem`: `true` when it is a call of a function of [`CLOSED`] whose
    /// arguments run no code at the import, a `register_parser_alias` term, or a pure `let`.
    ///
    /// A `let` item (`doLet := "let " >> optional "mut " >> letConfig >> letDecl`,
    /// `Lean/Parser/Do.lean`, lines 77-78; not `doLetArrow`, `let x ← e`, which runs an action)
    /// binds the value of a term: the `do` notation makes it a `let` around the rest of the block
    /// (`Lean/Elab/Do.lean`, `doLet`), so evaluating it runs no action; its local is then an
    /// identifier of the later items, read as its value (step S4h: a `fun` bound by `let` and
    /// given to a function-typed field is a stored function). This is `Batteries.Linter.Basic`'s
    /// first initializer (line 182: a fold bound by `let` and passed to
    /// `registerSimplePersistentEnvExtension`), which step S4f's check took for code (step S4g,
    /// entry 3).
    fn item(&mut self, item: &'s Syntax) -> bool {
        let k = kinds();
        if is_alias_item(item) {
            return true;
        }
        if item.is_of_kind(&k.do_seq_item) && item.get_arg(0).is_of_kind(&k.do_let) {
            if !self.r.pure_lets {
                return false;
            }
            let decl = item.get_arg(0).get_arg(3);
            let Some((name, value)) = let_binding(decl) else {
                // A pattern or equations: not read.
                return false;
            };
            // A function (`fun`, or binders) runs nothing when bound; where the local is
            // used decides what it is.
            let closed =
                has_binders(decl) || self.data_value(value, None, false, 0) != DataValue::Code;
            self.locals.push((name, value));
            return closed;
        }
        if !(item.is_of_kind(&k.do_seq_item) && item.get_arg(0).is_of_kind(&k.do_expr)) {
            return false;
        }
        self.closed_call(item.get_arg(0).get_arg(0))
            .unwrap_or(false)
    }
}

/// What an identifier names.
enum Resolved<'s> {
    Local(&'s Syntax),
    Const(Name),
    Consts(Vec<Name>),
    None,
}

/// The name and value of `let x := v` (`letDecl := letIdDecl`, `letIdDecl := letIdLhs " := "
/// term`, `Lean/Parser/Term.lean`); `None` for a pattern or equations.
fn let_binding(decl: &Syntax) -> Option<(Name, &Syntax)> {
    let id_decl = decl.get_arg(0);
    if id_decl.get_kind() != Name::dotted("Lean.Parser.Term.letIdDecl") {
        return None;
    }
    let lhs = id_decl.get_arg(0);
    let name = if lhs.is_ident() {
        lhs.get_id().clone()
    } else {
        lhs.get_arg(0).get_id().clone()
    };
    let value = id_decl.get_args().last()?;
    Some((name, value))
}

/// Whether `let x y := v` has binders (a function).
fn has_binders(decl: &Syntax) -> bool {
    decl.get_arg(0).get_arg(1).get_num_args() > 0
}

/// The `preresolved` constants of an identifier a quotation wrote: `resolveName`
/// (`Lean/Elab/Term/TermElabM.lean`, lines 2315-2325) takes them, when there are any, instead of
/// `resolveGlobalName` (an identifier with the macro scope of an expansion resolves only through
/// them). Empty for an identifier from the parser.
fn preresolved_decls(t: &Syntax) -> Vec<(Name, Vec<String>)> {
    match t {
        Syntax::Ident(id) => id
            .preresolved
            .iter()
            .filter_map(|p| match p {
                crate::syntax::Preresolved::Decl(n, projs) => Some((n.clone(), projs.clone())),
                crate::syntax::Preresolved::Namespace(_) => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// Why the `[init]` declarations of command `stx` run code in importers that the port does not
/// follow, or `None` when they do not (no `[init]` declaration, a `builtin_initialize`, or an
/// `initialize` block of `register_parser_alias` items only). No identifier is resolved here,
/// so a call of a function of the closed set counts as code the port does not follow (the
/// driver resolves them in the command's scope).
///
/// ```
/// use oxilean_syntax::frontend::initializers::opaque_initializer;
/// use oxilean_syntax::frontend::{FileConfig, Frontend};
/// let frontend = Frontend::toolchain().expect("shipped data");
/// let text = "import Lean\ninitialize pure ()\nbuiltin_initialize pure ()\n";
/// let out = frontend.parse_file(text, &FileConfig::plain("M.lean"));
/// assert!(opaque_initializer(&out.commands[0].output.syntax).is_some());
/// assert!(opaque_initializer(&out.commands[1].output.syntax).is_none());
/// ```
pub fn opaque_initializer(stx: &Syntax) -> Option<String> {
    opaque_initializer_in(
        stx,
        &Resolution {
            resolve: &|_| None,
            is_toolchain: &|_| false,
            pure_lets: true,
            check_stored: true,
            reg_rows: true,
        },
    )
}

/// [`opaque_initializer`] with the identifiers of the initializer resolved in the command's
/// scope: a block (or the value of `initialize x : T ← …`) made of calls of the closed set
/// ([`CLOSED`]) whose arguments run no code at the import and of `register_parser_alias` items
/// is followed.
pub(crate) fn opaque_initializer_in(stx: &Syntax, r: &Resolution<'_>) -> Option<String> {
    initializer_findings(stx, r).opaque
}

/// The findings of command `stx` ([`InitFindings`]): what it runs at the import that the port
/// does not follow, and the functions its closed-set registrations store.
pub(crate) fn initializer_findings(stx: &Syntax, r: &Resolution<'_>) -> InitFindings {
    let k = kinds();
    if stx.is_of_kind(&k.initialize) {
        // `declModifiers initializeKeyword (ident " : " term " ← ")? doSeq`.
        if stx.get_arg(1).get_arg(0).get_atom_val() != "initialize" {
            return InitFindings::default();
        }
        let mut reader = Reader {
            r,
            locals: Vec::new(),
            stored: Vec::new(),
            attributes: Vec::new(),
        };
        let closed = match do_items(stx.get_arg(3)) {
            // Every item is read (no short cut): the functions of a later closed-set call are
            // stored even when an earlier item runs code.
            Some(items) => {
                // Every item is read (no short cut): a later item's stored functions are
                // recorded after an earlier one runs code.
                let mut pure = true;
                for i in items {
                    pure &= reader.item(i);
                }
                pure
            }
            None => false,
        };
        let mut stored = reader.stored;
        if r.check_stored && r.reg_rows {
            reg_row_calls(stx, r, &mut stored);
        }
        return InitFindings {
            opaque: (!closed).then(|| {
                "an `initialize` runs code other than `register_parser_alias` and the closed \
                 set of registrations"
                    .into()
            }),
            stored,
            attributes: reader.attributes,
        };
    }
    let init = has_init_attribute(stx);
    let mut stored = Vec::new();
    if init && r.check_stored && r.reg_rows {
        reg_row_calls(stx, r, &mut stored);
    }
    InitFindings {
        opaque: init.then(|| "an `@[init]` declaration runs in importers".into()),
        stored,
        attributes: Vec::new(),
    }
}

/// The run times of a `reg` row's time column (`import`, `open`, `apply`, `erase`, `export`;
/// every other time of the table's vocabulary, `command`, `deriving`, `use`, `tactic`, `parse`,
/// `print`, `doc`, `server`, `set`, `init`, `any`, is [`CodeRunTime::Any`]).
fn run_times(times: &str) -> Vec<CodeRunTime> {
    let mut out: Vec<CodeRunTime> = Vec::new();
    for t in times.split(',') {
        let time = match t {
            "import" => Import,
            "open" => OpenNamespace,
            "apply" => Apply,
            "erase" => Erase,
            "export" => Export,
            _ => Any,
        };
        if !out.contains(&time) {
            out.push(time);
        }
    }
    out
}

/// **Registrations outside the closed set** (step S4l, entry 3 (a); finding A3 of the review of
/// S4i to S4k): every identifier of an `[init]` command that resolves (in the command's scope,
/// or through its preresolved constants) to a registration function of a `reg` row of the door
/// table ([`super::usercode::door_table`], `data/doors.tsv`) that [`CLOSED`] does not describe
/// stores the functions of that row's fields: one [`UserCodeEntry::StoredFunction`] per row,
/// which no measured answer lifts. Every occurrence counts, not only the head of an application
/// (a registration given as a value, `xs.forM registerDerivingHandler`, is called by the code it
/// is given to). Examples in Mathlib: `registerStatefulLinter` (`Mathlib/Tactic/Linter/Header.lean`,
/// run around every command of an importer, `Lean/Elab/Command.lean:202-213, 425-433`),
/// `registerGetEqnsFn` (`Mathlib/Tactic/Eqns.lean`, `Lean/Meta/Eqns.lean:137-140, 258`),
/// `registerDerivingHandler` (`Lean/Elab/Deriving/Basic.lean:282-309`).
///
/// What the text cannot see: a registration reached through a function of the file or of an
/// import (`initialize myHelper`, the run code of `@[init f]` in `f`'s body, a task the
/// initializer starts), an identifier that does not resolve. Such an initializer is
/// [`UserCodeEntry::Initializer`], which stays in force in every importer (step S4m: real Lean's
/// probe, `tests/mode_n/init_answers.rs`, cannot see a task that registers after the run, finding
/// F1 of the final check of S4l, fixture `ImpR.TaskInit`).
fn reg_row_calls(stx: &Syntax, r: &Resolution<'_>, out: &mut Vec<(Name, Name, Vec<CodeRunTime>)>) {
    let table = super::usercode::door_table();
    let reader = Reader {
        r,
        locals: Vec::new(),
        stored: Vec::new(),
        attributes: Vec::new(),
    };
    let mut found: Vec<Name> = Vec::new();
    let mut visit = |c: &Name| {
        if CLOSED.iter().any(|(n, _)| *c == Name::dotted(n)) || found.contains(c) {
            return;
        }
        if table.regs.iter().any(|(f, _, _)| f == c) {
            found.push(c.clone());
        }
    };
    let mut stack = vec![stx];
    while let Some(t) = stack.pop() {
        if t.is_ident() {
            match reader.resolve(t) {
                Resolved::Const(c) => visit(&c),
                Resolved::Consts(cs) => cs.iter().for_each(&mut visit),
                Resolved::Local(_) | Resolved::None => {}
            }
            continue;
        }
        stack.extend(t.get_args().iter().rev());
    }
    for c in found {
        for (f, field, times) in &table.regs {
            if *f != c {
                continue;
            }
            let entry = (c.clone(), Name::mk_simple(field), run_times(times));
            if !out.contains(&entry) {
                out.push(entry);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    /// The name of an attribute without its macro scopes (`Lean/Elab/Attributes.lean`, line 60;
    /// step S4w, part B, entry S4w-61): `@[init]` of a template is `init`.
    #[test]
    fn init_of_a_template_is_init() {
        use crate::name::{add_macro_scope, Name};
        use crate::syntax::Syntax;
        let instance = |name: Name| {
            let simple = Syntax::mk_node(
                Name::dotted("Lean.Parser.Attr.simple"),
                vec![Syntax::mk_ident(name), Syntax::mk_null_node(Vec::new())],
            );
            let kind = Syntax::mk_null_node(Vec::new());
            Syntax::mk_node(
                Name::dotted("Lean.Parser.Term.attrInstance"),
                vec![kind, simple],
            )
        };
        let init = Name::mk_simple("init");
        let scoped = |n: &Name| add_macro_scope(&Name::dotted("M._hygCtx"), n, 3);
        assert!(super::has_init_attribute(&instance(init.clone())));
        assert!(super::has_init_attribute(&instance(scoped(&init))));
        assert!(!super::has_init_attribute(&instance(scoped(
            &Name::mk_simple("inline")
        ))));
    }

    /// **`CLOSED` against the door table** (finding B2-F2 of the second review): for every
    /// registration of `CLOSED` that has `reg` rows, every field a row names is a function slot
    /// of its description (a parameter or a field of a described structure), so a stored
    /// function the table knows cannot be read as data; and every function slot of `CLOSED`
    /// whose registration has rows is one of those rows' fields. Taken from the embedded
    /// table, not from a list in this test.
    #[test]
    fn closed_describes_the_table_s_reg_rows() {
        fn funcs(params: &[super::Param], out: &mut Vec<String>) {
            for (name, slot) in params {
                match slot {
                    super::Slot::Func(..) => out.push((*name).to_owned()),
                    super::Slot::Struct(inner) => funcs(inner, out),
                    super::Slot::Data(_) => {}
                }
            }
        }
        let table = super::super::usercode::door_table();
        let mut with_rows = 0;
        for (f, params) in super::CLOSED {
            let name = crate::name::Name::dotted(f);
            let rows: Vec<&String> = table
                .regs
                .iter()
                .filter(|(g, _, _)| *g == name)
                .map(|(_, field, _)| field)
                .collect();
            if rows.is_empty() {
                continue;
            }
            with_rows += 1;
            let mut slots = Vec::new();
            funcs(params, &mut slots);
            for field in &rows {
                assert!(
                    slots.contains(field),
                    "{f}: the table's stored function {field} is not a function slot of CLOSED"
                );
            }
            for slot in &slots {
                assert!(
                    rows.contains(&slot),
                    "{f}: CLOSED's function slot {slot} is no reg row of the table"
                );
            }
        }
        assert!(with_rows > 0, "no registration of CLOSED has reg rows");
    }

    use crate::frontend::summary::{CodeRunTime, ModuleSummary, UserCodeEntry};
    use crate::frontend::{FileConfig, Frontend};
    use crate::name::Name;

    /// The entries of user code the driver records for `text` (a module `M` importing `Lean`).
    fn entries(text: &str) -> Vec<UserCodeEntry> {
        let frontend = Frontend::toolchain().expect("shipped data");
        let mut config = FileConfig::plain("M.lean");
        config.main_module = Name::mk_simple("M");
        let run = frontend.parse_file(&format!("import Lean\nopen Lean\n{text}"), &config);
        assert!(
            run.commands.iter().all(|c| c.after.unknown.is_none()),
            "{:?}",
            run.commands.last().map(|c| &c.after.unknown)
        );
        ModuleSummary::of_run(&run)
            .user_code
            .unwrap_or_default()
            .into_iter()
            .map(|u| u.entry)
            .collect()
    }

    /// **Registrations outside the closed set** (step S4l, entry 3 (a); finding A3): the
    /// initializers of `Mathlib.Tactic.Linter.Header`, `Mathlib.Tactic.Eqns` and
    /// `Mathlib.Tactic.DeriveCountable` (copied from the pinned Mathlib, with their `open`
    /// lines) record the functions of every `reg` row of the registration they call, after the
    /// generic `Initializer` entry; a registration given as a value counts too; a function of
    /// the file that registers (`helper`) is not seen by the text (the initializer's entry stays in force).
    #[test]
    fn registrations_outside_the_closed_set_store_functions() {
        let stored_of = |entries: &[UserCodeEntry]| -> Vec<(String, String)> {
            entries
                .iter()
                .filter_map(|e| match e {
                    UserCodeEntry::StoredFunction {
                        registration,
                        field,
                        ..
                    } => Some((registration.to_string(), field.to_string())),
                    _ => None,
                })
                .collect()
        };
        let header = entries(
            "open Elab Command Linter
initialize
  _ ← registerStatefulLinter (τ := Unit) (init := true) (post := fun stx atStart _ _ _ ↦ do
    if !atStart then
      return false
    headerLinter stx
    return false)
",
        );
        assert!(
            matches!(header.first(), Some(UserCodeEntry::Initializer { .. })),
            "{header:?}"
        );
        let stored = stored_of(&header);
        assert!(stored.contains(&(
            "Lean.Elab.Command.registerStatefulLinter".to_owned(),
            "post".to_owned()
        )));
        assert!(stored.contains(&(
            "Lean.Elab.Command.registerStatefulLinter".to_owned(),
            "pre".to_owned()
        )));
        let eqns = entries(
            "open Elab
initialize Lean.Meta.registerGetEqnsFn (fun name => do
  pure (eqnsAttribute.find? (← getEnv) name))
",
        );
        assert_eq!(
            stored_of(&eqns),
            vec![("Lean.Meta.registerGetEqnsFn".to_owned(), "f".to_owned())]
        );
        let countable = entries(
            "open Parser.Term Elab Deriving Meta
initialize
  registerDerivingHandler ``Countable mkCountableInstance
  registerTraceClass `Mathlib.Deriving.countable
",
        );
        assert_eq!(
            stored_of(&countable),
            vec![(
                "Lean.Elab.registerDerivingHandler".to_owned(),
                "handler".to_owned()
            )]
        );
        // Finding B2-F1 of the second review (probe `w11-s4k-review/r2/b/probes/PExt.lean`,
        // real Lean prints "USER CODE: PExt addImportedFn ran" while importing `PExt`): the
        // stored functions of a persistent extension run inside the importer's import, which
        // no measured answer sees; the text records them and no answer lifts them.
        let pext = entries(
            "open Lean
initialize pextExt : PersistentEnvExtension Name Name (List Name) ←
  registerPersistentEnvExtension {
    mkInitial := pure []
    addImportedFn := fun _ => do
      IO.println \"USER CODE: PExt addImportedFn ran\"
      pure []
    addEntryFn := fun s n => n :: s
    exportEntriesFn := fun s => s.toArray
  }
",
        );
        assert!(
            stored_of(&pext).contains(&(
                "Lean.registerPersistentEnvExtension".to_owned(),
                "addImportedFn".to_owned()
            )),
            "{pext:?}"
        );
        let as_value = entries(
            "open Elab
initialize [``Nat].forM (fun n => registerDerivingHandler n fun _ => pure false)
",
        );
        assert_eq!(
            stored_of(&as_value),
            vec![(
                "Lean.Elab.registerDerivingHandler".to_owned(),
                "handler".to_owned()
            )]
        );
        let helper = entries(
            "open Elab Command
def helper : IO Unit := addLinter { name := `l, run := fun _ => pure () }
initialize helper
",
        );
        assert!(stored_of(&helper).is_empty(), "{helper:?}");
        assert!(matches!(
            helper.as_slice(),
            [UserCodeEntry::Initializer { .. }]
        ));
    }

    /// The attributes the summary of `text` (a module `M` importing `Lean`) lists as defined.
    fn defined(text: &str) -> Vec<(String, String)> {
        let frontend = Frontend::toolchain().expect("shipped data");
        let mut config = FileConfig::plain("M.lean");
        config.main_module = Name::mk_simple("M");
        let run = frontend.parse_file(&format!("import Lean\nopen Lean\n{text}"), &config);
        ModuleSummary::of_run(&run)
            .attributes_defined
            .unwrap_or_default()
            .into_iter()
            .map(|d| (d.attr.to_string(), d.decl.to_string()))
            .collect()
    }

    /// `attributes_defined` (step S4i, decision D4.1): the names of the three attribute
    /// registrations, as a literal, through a `let` local and as a named argument, with the
    /// declaration that registers each (anonymous for an `initialize` without a name, the
    /// namespace prefixed); an extension's `name` is no attribute, a name the port does not
    /// read as a literal is not listed (`tagE`), nor a registration inside a nested `do` term,
    /// which the port does not follow (`pF`: the initializer is an `Initializer` entry).
    #[test]
    fn attributes_defined_are_recorded() {
        let text = "initialize registerBuiltinAttribute { name := `a1, descr := \"d\", add := fun _ _ _ => pure () }
namespace N
initialize tagB : TagAttribute ← registerTagAttribute `tagB \"d\"
end N
initialize pC : ParametricAttribute Nat ←
  let n := `pC
  registerParametricAttribute { name := n, descr := \"d\", getParam := fun _ _ => pure 0 }
initialize tagD : TagAttribute ← registerTagAttribute (name := `tagD) \"d\"
initialize ext : SimplePersistentEnvExtension Name NameSet ← registerSimplePersistentEnvExtension { name := `notAttr, addEntryFn := fun s _ => s, addImportedFn := fun _ => {} }
initialize tagE : TagAttribute ← registerTagAttribute (Name.mkSimple \"tagE\") \"d\"
initialize pF : ParametricAttribute Nat ← do
  let n := `pF
  registerParametricAttribute { name := n, descr := \"d\", getParam := fun _ _ => pure 0 }
";
        assert_eq!(
            defined(text),
            [
                ("a1", "[anonymous]"),
                ("tagB", "N.tagB"),
                ("pC", "pC"),
                ("tagD", "tagD"),
            ]
            .map(|(a, d)| (a.to_owned(), d.to_owned()))
            .to_vec()
        );
    }

    fn stored(registration: &str, field: &str, runs: &[CodeRunTime]) -> UserCodeEntry {
        UserCodeEntry::StoredFunction {
            module: Name::mk_simple("M"),
            registration: Name::dotted(registration),
            field: Name::mk_simple(field),
            runs: runs.to_vec(),
        }
    }

    /// Data arguments only (names, strings, literals, `.c` of the parameter's toolchain type,
    /// toolchain constants, structure instances of data): nothing recorded.
    #[test]
    fn data_arguments_record_nothing() {
        let text = "initialize registerTraceClass `M.t (inherited := true)
initialize tagA : TagAttribute ← registerTagAttribute `tagA \"d\" (applicationTime := .afterCompilation) (asyncMode := .mainOnly)
initialize refA : IO.Ref (Array Nat) ← IO.mkRef #[1, 2]
initialize extA : TagDeclarationExtension ← mkTagDeclarationExtension (asyncMode := .mainOnly)
";
        assert_eq!(entries(text), Vec::new());
    }

    /// A `fun` for a function-typed field or parameter, a `let`-bound `fun` named by a field
    /// abbreviation, a `·` section, a field with binders: stored functions, with their run
    /// times; data beside them stays data.
    #[test]
    fn functions_are_stored() {
        let text = "initialize registerBuiltinAttribute { name := `a1, descr := \"d\", add := fun _ _ _ => pure (), erase := fun _ => pure () }
initialize extB : SimplePersistentEnvExtension Nat Nat ←
  let addEntryFn := fun (s : Nat) (n : Nat) => s + n
  registerSimplePersistentEnvExtension { addImportedFn := (·.size), addEntryFn }
initialize tagB : TagAttribute ← registerTagAttribute `tagB \"d\" (validate := fun _ => pure ())
initialize scB : SimpleScopedEnvExtension Nat Nat ← registerSimpleScopedEnvExtension { initial := 0, addEntry s e := s + e }
";
        let all = [
            CodeRunTime::Import,
            CodeRunTime::OpenNamespace,
            CodeRunTime::Apply,
        ];
        assert_eq!(
            entries(text),
            vec![
                stored(
                    "Lean.registerBuiltinAttribute",
                    "add",
                    &[CodeRunTime::Apply]
                ),
                stored(
                    "Lean.registerBuiltinAttribute",
                    "erase",
                    &[CodeRunTime::Erase]
                ),
                stored(
                    "Lean.registerSimplePersistentEnvExtension",
                    "addImportedFn",
                    &[CodeRunTime::Import]
                ),
                stored(
                    "Lean.registerSimplePersistentEnvExtension",
                    "addEntryFn",
                    &[CodeRunTime::Apply]
                ),
                stored(
                    "Lean.registerTagAttribute",
                    "validate",
                    &[CodeRunTime::Apply]
                ),
                stored("Lean.registerSimpleScopedEnvExtension", "addEntry", &all),
            ]
        );
    }

    /// An identifier that does not resolve, or resolves outside the toolchain, in a data
    /// argument is code run at the import (finding B4: it was taken for pure); `none` for an
    /// `Option`-typed function field is its default and stores nothing; a field the table does
    /// not list is not classified (a stored function run at any time).
    #[test]
    fn unresolved_and_unlisted() {
        let text = "def myName : Name := `x
initialize registerTraceClass myName
initialize registerTraceClass noSuchConstant
initialize extC : SimplePersistentEnvExtension Nat Nat ← registerSimplePersistentEnvExtension { addEntryFn := Nat.add, addImportedFn := fun _ => 0, replay? := none, toArrayFn := List.toArray }
";
        let opaque = UserCodeEntry::Initializer {
            module: Name::mk_simple("M"),
            why: "an `initialize` runs code other than `register_parser_alias` and the closed \
                  set of registrations"
                .to_owned(),
        };
        assert_eq!(
            entries(text),
            vec![
                opaque.clone(),
                opaque,
                // A toolchain function given for a function-typed field is stored too.
                stored(
                    "Lean.registerSimplePersistentEnvExtension",
                    "addEntryFn",
                    &[CodeRunTime::Apply]
                ),
                stored(
                    "Lean.registerSimplePersistentEnvExtension",
                    "addImportedFn",
                    &[CodeRunTime::Import]
                ),
                stored(
                    "Lean.registerSimplePersistentEnvExtension",
                    "toArrayFn",
                    &[CodeRunTime::Export]
                ),
            ]
        );
    }
}
