//! **Command macros a file defines** (design W11, M2 class 2; step S2b): the template of a
//! `macro … : command => `(…)` and its instantiation at a use of the command, and the targets
//! of the rules a command declares (`macro_rules`, `elab_rules`, elaborator attributes).
//!
//! What Lean does, and what is ported here:
//!
//! * `elabMacro` (`Lean/Elab/Macro.lean`, lines 18-47) turns `macro $args* : cat => rhs` into
//!   `syntax $stxParts* : cat` and `macro_rules | `($pat) => rhs` with the pattern
//!   `mkNode kind patArgs`: **one pattern child per macro argument** (`expandMacroArg`,
//!   `Lean/Elab/MacroArgUtil.lean`, lines 19-50): a string is a token antiquotation, a named
//!   argument `x:stx` binds `x` (a splice `$x?`, `$x*`, `$x,*` for `optional`, `many`,
//!   `sepBy`), an unnamed one a fresh hygienic `x` nothing can refer to. The use of the command
//!   is a node of `kind` whose children the command's own parser produced, one per argument, so
//!   the pattern matches it positionally; a named argument is bound to its child.
//! * The right-hand side is a term (`rhs.getArgs.size == 1`, the case of every `macro` the
//!   parser of this toolchain produces); when that term is a syntax quotation, its value is
//!   `quoteSyntax` of the quotation's body (`Lean/Elab/Quotation.lean`, lines 112-190):
//!   identifiers get the macro scope of the expansion (`addMacroScope quotCtx val scp`), atoms
//!   and nodes are rebuilt, an antiquotation `$x` is the syntax bound to `x`, and a suffix splice
//!   inside a null node (`$x?`, `$x*`, `$x,*`) contributes the children of the bound null node
//!   (`Option` / `TSyntaxArray.raw` / `TSepArray.elemsAndSeps`, which are those children).
//! * `elabCommand` (`Lean/Elab/Command.lean`, lines 774-860) expands a command with
//!   `expandMacroImpl?` and elaborates the expansion in its place (a null node is a list of
//!   commands); a command of a kind with neither a macro nor an elaborator fails with
//!   "elaboration function for `k` has not been implemented" ([`no_elaborator_message`]).
//!
//! * An antiquotation whose term is not a pattern variable, `$(e)`, is evaluated when `e` is
//!   built from a closed set of Lean functions (`x.getId`, name, string and number literals,
//!   `++` on names and strings, `mkIdent`, `quote` of a name or a literal, application, `$`,
//!   `<|`, parentheses), its identifiers resolved in the scope of the `macro` command as Lean
//!   elaborates the `macro_rules` there: the module `macro_eval` (step S4b) lists the set with
//!   each function's Lean source. An identifier that resolves to nothing is Lean's "Unknown
//!   identifier" error: the `macro_rules` is not added ([`CommandMacro::rules_error`]).
//!
//! What the template does not instantiate is a named outcome ([`TemplateError`]), never a guess:
//! a right-hand side that is not a quotation (Lean code), an antiquotation whose term is outside
//! that closed set (another function, a Lean variable), an antiquotation splice `$[…]*`, a token
//! antiquotation, a nested quotation, a missing node.
//!
//! The macro scope context and number are the caller's: the driver gives Lean's (the command's
//! `<main module>.<idx>._hygCtx`, and Lean's `nextMacroScope` as every `elabCommand` step and
//! every macro entry tried in the command took it: 3 for a macro used as a top-level command,
//! `_hyg.5` for a nested use, `_hyg.11` under `open X in`; module `frontend::hygiene`, step
//! S4d). After an elaborator whose scopes the port does not count, a hygienic registration is
//! the named gap `MacroScopeUnknown` (the number reaches the parser state when the template
//! declares `syntax (name := k) …`, whose kind is the hygienic name). Quoted identifiers carry
//! `preresolved` bindings (`resolveGlobalName` and `resolveNamespaceCore` at the quotation,
//! `Lean/Elab/Quotation.lean`, lines 114-130) only where the port reads them, in the parser
//! names of a `syntax`, in the type and body of a definition and in the target of Batteries'
//! `alias` (`recorded_constants`, step S4w, part B, entries S4w-75, 76 and 82 to 85). They reach
//! the parser state too where a command
//! resolves the identifier as a namespace or constant (`open Inner` in a macro defined inside
//! `namespace P` opens `P.Inner` wherever it is used: real Lean, fixture `u_tmpl_preres` of
//! `tests/frontend_imported_rules_lean.rs`), so a template with an identifier of its own text
//! inside `open`, `export` or `attribute` is not instantiated
//! ([`TemplateError::Preresolved`]). The bindings travel with the identifier: a template that
//! hands a name of its own to a second macro (`` `(zzopen zzN) ``, and `zzopen n` is `open $n`)
//! has `open` read what the FIRST quotation recorded (real Lean: `c10_preres_open`;
//! through two macros: `p11_preres_forms`), so the second template is not instantiated either where such a name, one
//! with macro scopes, takes the place of a namespace or constant Lean resolves (step S4w,
//! part B, entry S4w-66: `Reads`).

use super::coercions::{coerce, InForce};
pub(crate) use super::macro_eval::Resolver;
use super::macro_eval::{check_term, eval_antiquot, Func, Resolution};
use super::macro_types::{Types, VarType};
use super::names::{is_private_name, mk_private_name};
use crate::name::{add_macro_scope, Name};
use crate::syntax::{kinds, Preresolved, SourceInfo, Syntax};
use std::collections::HashMap;
use std::fmt;
use std::sync::OnceLock;

/// Why a command macro's template cannot be instantiated (the driver's
/// `StateGapCause::MacroNotExpanded`).
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum TemplateError {
    /// The `macro` command does not have the shape `elabMacro` matches.
    Shape,
    /// The right-hand side is not a syntax quotation (Lean code computes the expansion).
    NotAQuotation,
    /// An antiquotation whose term is not a pattern variable (`$(e)`, a Lean variable).
    AntiquotTerm(String),
    /// An antiquotation splice `$[…]`, a token antiquotation or an escaped antiquotation.
    Splice,
    /// A quotation inside the quotation.
    NestedQuotation,
    /// A missing node in the quotation (a parse error).
    Missing,
    /// The use has another number of children than the macro has arguments.
    Arity {
        /// Arguments of the macro.
        expected: usize,
        /// Children of the use.
        found: usize,
    },
    /// A splice of a variable bound to something that is not a null node, or a plain
    /// antiquotation of a variable bound to a null node (a type error in Lean).
    BindingShape(Name),
    /// A template an imported module's summary records as not instantiated, or whose
    /// recorded body does not read (the reason).
    Recorded(String),
    /// A term of the template at a place that wants another type of syntax, where the port finds
    /// no coercion that Lean has and that keeps the parts of an array: Lean refuses the
    /// `macro_rules`, or puts something else there (step S4w, part B, entry S4w-90).
    AntiquotType {
        /// The term: a variable, or the kind of another term.
        term: String,
        /// The kinds of the place.
        place: String,
    },
    /// An identifier of the template's own text inside a command that resolves it as a
    /// namespace or constant (`open`, `export`, `attribute`): Lean resolves it where the macro is
    /// defined (`quoteSyntax` records the namespaces and constants it denotes there as
    /// `preresolved`, `Lean/Elab/Quotation.lean`, lines 114-130, and `resolveNamespace` /
    /// `resolveGlobalConst` read those first, `Lean/ResolveName.lean`, lines 358-367); the port
    /// does not record them. The template may be the one of another macro that handed the
    /// identifier over. Also an identifier the port records a constant for (the kind is then
    /// `Lean.Parser.Syntax.cat`, a definition's or `alias`), where Lean may have found one it
    /// generated and the port lacks (step S4w, part B, entries S4w-83 and S4w-85).
    Preresolved(Name),
}

impl fmt::Display for TemplateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TemplateError::Shape => write!(f, "the macro command has an unexpected shape"),
            TemplateError::NotAQuotation => {
                write!(f, "the right-hand side is not a syntax quotation")
            }
            TemplateError::AntiquotTerm(t) => {
                write!(f, "an antiquotation term is not a pattern variable: {t}")
            }
            TemplateError::Splice => write!(f, "an antiquotation splice or token antiquotation"),
            TemplateError::NestedQuotation => write!(f, "a quotation inside the quotation"),
            TemplateError::Missing => write!(f, "a missing node in the quotation"),
            TemplateError::Arity { expected, found } => {
                write!(f, "{found} children for {expected} macro arguments")
            }
            TemplateError::BindingShape(x) => write!(f, "the binding of {x} has another shape"),
            TemplateError::Recorded(reason) => write!(f, "{reason}"),
            TemplateError::AntiquotType { term, place } => write!(
                f,
                "the type of `{term}` is not shown to fit a place of the kind `{place}`"
            ),
            TemplateError::Preresolved(kind) => write!(
                f,
                "an identifier of the template inside `{kind}` is resolved where the macro is \
                 defined (preresolved)"
            ),
        }
    }
}

struct Kinds {
    macro_: Name,
    macro_tail: Name,
    macro_arg: Name,
    macro_rules: Name,
    elab_rules: Name,
    term_quot: Name,
    dynamic_quot: Name,
    attr_simple: Name,
    /// `Lean.Parser.Attr.macro`: `@[macro k]` (`macro` is a keyword, so the attribute has its
    /// own parser, `Lean/Parser/Attr.lean`, line 41: `"macro " >> ident`).
    attr_macro: Name,
    attr_instance: Name,
    attr_kind: Name,
    scoped: Name,
    local: Name,
    /// The commands that resolve an identifier as a namespace or a constant.
    resolving: [Name; 3],
    /// `Lean.Parser.Syntax.cat`: an item of a `syntax`, `macro` or `elab` that names a parser.
    syntax_cat: Name,
    /// `def` and `abbrev`, whose type and body the parser reads.
    definitions: [Name; 2],
}

fn cmd_kinds() -> &'static Kinds {
    static CELL: OnceLock<Kinds> = OnceLock::new();
    CELL.get_or_init(|| Kinds {
        macro_: Name::dotted("Lean.Parser.Command.macro"),
        macro_tail: Name::dotted("Lean.Parser.Command.macroTail"),
        macro_arg: Name::dotted("Lean.Parser.Command.macroArg"),
        macro_rules: Name::dotted("Lean.Parser.Command.macro_rules"),
        elab_rules: Name::dotted("Lean.Parser.Command.elab_rules"),
        term_quot: Name::dotted("Lean.Parser.Term.quot"),
        dynamic_quot: Name::dotted("Lean.Parser.Term.dynamicQuot"),
        attr_simple: Name::dotted("Lean.Parser.Attr.simple"),
        attr_macro: Name::dotted("Lean.Parser.Attr.macro"),
        attr_instance: Name::dotted("Lean.Parser.Term.attrInstance"),
        attr_kind: Name::dotted("Lean.Parser.Term.attrKind"),
        scoped: Name::dotted("Lean.Parser.Term.scoped"),
        local: Name::dotted("Lean.Parser.Term.local"),
        resolving: [
            Name::dotted("Lean.Parser.Command.open"),
            Name::dotted("Lean.Parser.Command.export"),
            Name::dotted("Lean.Parser.Command.attribute"),
        ],
        syntax_cat: Name::dotted("Lean.Parser.Syntax.cat"),
        definitions: [
            Name::dotted("Lean.Parser.Command.definition"),
            Name::dotted("Lean.Parser.Command.abbrev"),
        ],
    })
}

/// The body of a syntax quotation node (`` `(…) `` of any category: argument 1; `` `(cat| …) ``:
/// argument 3), or `None` when `stx` is not a quotation (`getQuotKind`'s cases:
/// `Lean/Elab/Quotation.lean`, lines 203-215: `Command.quot`, `Term.quot`, `Tactic.quot`,
/// `Tactic.quotSeq`, any `k.quot`, `dynamicQuot`).
pub(crate) fn quotation_body(stx: &Syntax) -> Option<&Syntax> {
    let k = cmd_kinds();
    let kind = stx.get_kind();
    if kind == k.dynamic_quot {
        return Some(stx.get_arg(3));
    }
    if kind == k.term_quot || kind.last_str() == Some("quot") {
        return Some(stx.get_arg(1));
    }
    if kind.last_str() == Some("quotSeq") {
        return Some(stx.get_arg(1));
    }
    None
}

pub(crate) fn is_quotation(stx: &Syntax) -> bool {
    matches!(stx, Syntax::Node(_)) && quotation_body(stx).is_some()
}

/// The template of a command macro: the pattern variables by argument position and the body of
/// the right-hand side's quotation, checked once when the macro is defined.
#[derive(Clone, Debug)]
pub struct CommandMacro {
    /// One entry per macro argument: the name a named argument binds, `None` for the others.
    vars: Vec<Option<Name>>,
    /// The quotation's body (`quoteSyntax`'s input), or why it cannot be instantiated.
    body: Result<Syntax, TemplateError>,
    /// The identifiers of antiquotation terms that are functions of the closed set.
    funcs: HashMap<Name, Func>,
    /// What the identifiers of the template's own text denote where the macro is defined
    /// ([`recorded_constants`]).
    constants: HashMap<Name, Denoted>,
    /// Lean's error when the right-hand side does not elaborate (an unknown identifier).
    rules_error: Option<String>,
}

impl CommandMacro {
    /// Reads a `macro` command tree (`elabMacro`'s match, `Lean/Elab/Macro.lean`, lines 18-20):
    /// the arguments `$args:macroArg*` (argument 7) and the right-hand side of `macroTail`
    /// (argument 8). `None` when `stx` is not a `macro` command of that shape.
    ///
    /// ```
    /// use oxilean_syntax::command::cmd_macro::CommandMacro;
    /// use oxilean_syntax::syntax::Syntax;
    /// assert!(CommandMacro::of_macro(&Syntax::mk_atom("macro")).is_none());
    /// ```
    pub fn of_macro(stx: &Syntax) -> Option<CommandMacro> {
        CommandMacro::of_macro_in(stx, &|_: &Name| Err("no scope to resolve it in"))
    }

    /// [`CommandMacro::of_macro`] with the identifiers of antiquotation terms resolved by
    /// `resolve` (`resolveGlobalName` in the scope of the `macro` command; an error when no scope
    /// is known, and the template is then not instantiated).
    pub(crate) fn of_macro_in(stx: &Syntax, resolve: &Resolver<'_>) -> Option<CommandMacro> {
        CommandMacro::of_macro_at(stx, resolve, None)
    }

    /// [`CommandMacro::of_macro_in`] at the place `site`, where the constants of the template's
    /// identifiers are recorded.
    pub(crate) fn of_macro_at(
        stx: &Syntax,
        resolve: &Resolver<'_>,
        site: Option<&MacroSite<'_>>,
    ) -> Option<CommandMacro> {
        let k = cmd_kinds();
        if !(stx.is_of_kind(&k.macro_) && stx.get_num_args() == 9) {
            return None;
        }
        let tail = stx.get_arg(8);
        if !tail.is_of_kind(&k.macro_tail) {
            return None;
        }
        let vars: Vec<Option<Name>> = stx
            .get_arg(7)
            .get_args()
            .iter()
            .map(|arg| {
                // `macroArg := optional (atomic (ident >> checkNoWsBefore >> ":")) >> syntaxParser`.
                if arg.is_of_kind(&k.macro_arg) {
                    arg.get_arg(0)
                        .get_args()
                        .first()
                        .map(|id| id.get_id().clone())
                } else {
                    None
                }
            })
            .collect();
        let rhs = tail.get_arg(3);
        let names: Vec<Name> = vars.iter().flatten().cloned().collect();
        let mut res = Resolution::default();
        // `rhs.getArgs.size == 1`: the right-hand side is a term (`elabMacro`, line 35).
        let body = if rhs.get_num_args() == 1 {
            // A quotation by its KIND: `Lean.Parser.Term.quot` and the others have an elaborator
            // (`elab_stx_quot`, `Lean/Elab/Quotation.lean`, lines 255-259); a user's node whose
            // kind ends in `quot` or `quotSeq` is a term Lean has no elaborator for, and the
            // rule is not added (step S4w, part B, entry S4w-62; real Lean: `p11_quot_body`,
            // `p11_kind_odd`).
            let quoted = rhs.get_arg(0);
            match quotation_body(quoted).filter(|_| is_data_quotation(quoted)) {
                Some(body) => {
                    let ctx = Check {
                        vars: &names,
                        resolve,
                    };
                    ctx.body(body, &mut res).map(|()| body.clone())
                }
                None => Err(TemplateError::NotAQuotation),
            }
        } else {
            Err(TemplateError::Shape)
        };
        // An identifier that resolves to nothing: the elaboration of the `macro_rules` throws
        // (`throwError "Unknown identifier"`, `Lean/Elab/Term.lean`), so no rule is added.
        let rules_error = match (&body, res.unknown.first()) {
            (Ok(_), Some(id)) => Some(format!("Unknown identifier `{id}`")),
            _ => None,
        };
        // Identifiers Lean resolves where the macro is defined: not followed by the port.
        let body = body.and_then(|b| match preresolved_in(&b) {
            Some(kind) => Err(TemplateError::Preresolved(kind)),
            None => Ok(b),
        });
        // The coercions, or a term of another type.
        let body = match (body, site) {
            (Ok(b), Some(site)) => {
                let args = vars.iter().zip(stx.get_arg(7).get_args());
                let types: HashMap<Name, VarType> = args
                    .filter_map(|(v, a)| Some((v.clone()?, (site.variable)(a)?)))
                    .collect();
                typed(b, &types, &res.funcs, site)
            }
            (body, _) => body,
        };
        let (body, constants) = match (body, site) {
            (Ok(b), Some(site)) => match recorded_constants(&b, site) {
                Ok(found) => (Ok(b), found),
                Err(e) => (Err(e), HashMap::new()),
            },
            (body, _) => (body, HashMap::new()),
        };
        Some(CommandMacro {
            vars,
            body,
            funcs: res.funcs,
            constants,
            rules_error,
        })
    }

    /// Lean's error when the right-hand side of the macro does not elaborate in the scope of the
    /// `macro` command (an identifier of an antiquotation term that resolves to nothing): the
    /// command then registers its syntax and no `macro_rules`.
    ///
    /// ```
    /// use oxilean_syntax::command::cmd_macro::CommandMacro;
    /// use oxilean_syntax::frontend::{FileConfig, Frontend};
    /// let frontend = Frontend::toolchain().expect("shipped data");
    /// let text = "macro \"mk_def \" x:ident : command => `(def $x := 1)\n";
    /// let out = frontend.parse_file(text, &FileConfig::plain("M.lean"));
    /// let m = CommandMacro::of_macro(&out.commands[0].output.syntax).expect("a macro");
    /// assert!(m.rules_error().is_none());
    /// ```
    pub fn rules_error(&self) -> Option<&str> {
        self.rules_error.as_deref()
    }

    /// Whether the right-hand side can be instantiated (else why not).
    ///
    /// ```
    /// use oxilean_syntax::command::cmd_macro::CommandMacro;
    /// use oxilean_syntax::frontend::{FileConfig, Frontend};
    /// let frontend = Frontend::toolchain().expect("shipped data");
    /// let text = "macro \"mk_def \" x:ident : command => `(def $x := 1)\n";
    /// let out = frontend.parse_file(text, &FileConfig::plain("M.lean"));
    /// let m = CommandMacro::of_macro(&out.commands[0].output.syntax).expect("a macro");
    /// assert!(m.instantiable().is_ok());
    /// ```
    pub fn instantiable(&self) -> Result<(), TemplateError> {
        self.body.as_ref().map(|_| ()).map_err(Clone::clone)
    }

    /// The expansion of `use_` (a node of the macro's kind): the pattern matched positionally,
    /// then `quoteSyntax` of the body with `scope` as the macro scope of the expansion and
    /// `main_module` as the quotation context (`quotCtx`, the module the macro is used in).
    ///
    /// ```
    /// use oxilean_syntax::command::cmd_macro::CommandMacro;
    /// use oxilean_syntax::frontend::{FileConfig, Frontend};
    /// use oxilean_syntax::name::Name;
    /// let frontend = Frontend::toolchain().expect("shipped data");
    /// let text = "macro \"mk_def \" x:ident : command => `(def $x := 1)\nmk_def foo\n";
    /// let out = frontend.parse_file(text, &FileConfig::plain("M.lean"));
    /// let m = CommandMacro::of_macro(&out.commands[0].output.syntax).expect("a macro");
    /// let use_ = &out.commands[1].output.syntax;
    /// let expansion = m.expand(use_, &Name::mk_simple("M"), 1).expect("an expansion");
    /// assert!(expansion.get_kind().to_string().ends_with(".declaration"));
    /// ```
    pub fn expand(
        &self,
        use_: &Syntax,
        main_module: &Name,
        scope: u64,
    ) -> Result<Syntax, TemplateError> {
        let body = self.body.as_ref().map_err(Clone::clone)?;
        if use_.get_num_args() != self.vars.len() {
            return Err(TemplateError::Arity {
                expected: self.vars.len(),
                found: use_.get_num_args(),
            });
        }
        let mut binds: HashMap<Name, Syntax> = HashMap::new();
        for (var, child) in self.vars.iter().zip(use_.get_args()) {
            if let Some(var) = var {
                binds.insert(var.clone(), child.clone());
            }
        }
        let quote = Quote {
            binds: &binds,
            funcs: &self.funcs,
            constants: &self.constants,
            main_module,
            scope,
            info: expansion_info(use_),
        };
        quote.syntax(body)
    }

    /// What a module summary records of the template for the module's importers (step S4c,
    /// entry 1 (b)): a `macro` command's `macro_rules` is an entry of `macroAttribute` that
    /// Lean exports with the module (global and scoped entries), and an importer runs it on its
    /// own commands. The body is recorded in the canonical bracket form ([`crate::canon`]):
    /// nothing of the instantiation reads the body's positions (`quoteSyntax`'s port gives every
    /// atom and identifier the use's position and every node none, and the antiquotation terms
    /// of the module `macro_eval` read no position), and the identifiers of a template come from
    /// source text, whose raw form determines the name (a body whose canonical text does not
    /// read back to the same tree is recorded as outside, with the reason). The functions of
    /// the antiquotation terms are recorded as resolved in the scope of the `macro` command
    /// (where Lean elaborates the `macro_rules`).
    ///
    /// ```
    /// use oxilean_syntax::command::cmd_macro::CommandMacro;
    /// use oxilean_syntax::frontend::{FileConfig, Frontend};
    /// use oxilean_syntax::name::Name;
    /// let frontend = Frontend::toolchain().expect("shipped data");
    /// let text = "macro \"mk_def \" x:ident : command => `(def $x := 1)\nmk_def foo\n";
    /// let out = frontend.parse_file(text, &FileConfig::plain("M.lean"));
    /// let m = CommandMacro::of_macro(&out.commands[0].output.syntax).expect("a macro");
    /// let again = CommandMacro::of_record(&m.record());
    /// let use_ = &out.commands[1].output.syntax;
    /// let main = Name::mk_simple("M");
    /// assert_eq!(
    ///     format!("{:?}", again.expand(use_, &main, 3)),
    ///     format!("{:?}", m.expand(use_, &main, 3))
    /// );
    /// ```
    pub fn record(&self) -> TemplateRecord {
        let mut funcs: Vec<(Name, Func)> =
            self.funcs.iter().map(|(n, f)| (n.clone(), *f)).collect();
        funcs.sort_by(|a, b| a.0.cmp(&b.0));
        let (body, outside) = match &self.body {
            Ok(body) => {
                let text = crate::canon::print(body);
                match crate::canon::read_tree_strict(&text) {
                    Ok(back) if same_tree(body, &back) => (Some(text), None),
                    _ => (
                        None,
                        Some("the template's canonical text does not read back to its tree".into()),
                    ),
                }
            }
            Err(e) => (None, Some(e.to_string())),
        };
        let mut constants: Vec<RecordedConstants> = self
            .constants
            .iter()
            .map(|(id, found)| (id.clone(), found.clone()))
            .collect();
        constants.sort();
        TemplateRecord {
            vars: self.vars.clone(),
            body,
            outside,
            funcs,
            constants,
        }
    }

    /// The template a module summary recorded ([`CommandMacro::record`]); a record whose body
    /// does not read is a template that is not instantiated ([`TemplateError::Recorded`]).
    pub fn of_record(record: &TemplateRecord) -> CommandMacro {
        let body = match (&record.body, &record.outside) {
            (Some(text), None) => crate::canon::read_tree_strict(text)
                .map_err(|e| TemplateError::Recorded(format!("the recorded template: {e}"))),
            (_, Some(reason)) => Err(TemplateError::Recorded(reason.clone())),
            (None, None) => Err(TemplateError::Recorded("no body recorded".into())),
        };
        CommandMacro {
            vars: record.vars.clone(),
            body,
            funcs: record.funcs.iter().cloned().collect(),
            constants: record.constants.iter().cloned().collect(),
            rules_error: None,
        }
    }
}

/// The source information `quoteSyntax` gives the atoms and identifiers of an expansion of
/// `use_` (`SourceInfo.fromRef` of the macro's reference, synthetic, not canonical).
fn expansion_info(use_: &Syntax) -> SourceInfo {
    match (use_.get_pos(false), use_.get_tail_pos(false)) {
        (Some(pos), Some(end_pos)) => SourceInfo::Synthetic {
            pos,
            end_pos,
            canonical: false,
        },
        _ => SourceInfo::None,
    }
}

/// What a module summary records of a command macro's template ([`CommandMacro::record`]).
#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct TemplateRecord {
    /// One entry per macro argument: the name a named argument binds.
    vars: Vec<Option<Name>>,
    /// The quotation's body in canonical bracket form.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    body: Option<String>,
    /// Why the template is not instantiated.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    outside: Option<String>,
    /// The identifiers of antiquotation terms that are functions of the closed set.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    funcs: Vec<(Name, Func)>,
    /// What the identifiers of the template's own text denote where the macro is defined (format
    /// 31, step S4w, part B, entries S4w-75 and S4w-76).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    constants: Vec<RecordedConstants>,
}

/// The constants an identifier denotes, each with the field accesses behind it
/// (`Syntax.Preresolved.decl`).
pub(crate) type Denoted = Vec<(Name, Vec<String>)>;

/// An identifier of a template with the constants it denotes.
type RecordedConstants = (Name, Denoted);

/// Whether two trees are equal up to source information (kinds, atoms, identifiers' raw text,
/// names and bindings).
pub(crate) fn same_tree(a: &Syntax, b: &Syntax) -> bool {
    let mut todo: Vec<(&Syntax, &Syntax)> = vec![(a, b)];
    while let Some((a, b)) = todo.pop() {
        match (a, b) {
            (Syntax::Missing, Syntax::Missing) => {}
            (Syntax::Atom(x), Syntax::Atom(y)) if x.val == y.val => {}
            (Syntax::Ident(x), Syntax::Ident(y))
                if x.raw_val == y.raw_val && x.val == y.val && x.preresolved == y.preresolved => {}
            (Syntax::Node(x), Syntax::Node(y))
                if x.kind == y.kind && x.args.len() == y.args.len() =>
            {
                todo.extend(x.args.iter().zip(y.args.iter()));
            }
            _ => return false,
        }
    }
    true
}

/// The scope of the checks of a template: the pattern variables and the resolver.
struct Check<'c, 'r> {
    vars: &'c [Name],
    resolve: &'c Resolver<'r>,
}

/// What an identifier of a macro's right-hand side denotes where the macro is defined.
#[derive(Clone, Debug, Default)]
pub(crate) struct Found {
    pub(crate) constants: Denoted,
    /// On the way Lean may have found a constant it generated, which the port lacks.
    pub(crate) in_doubt: bool,
}

/// The place of a `macro` command, for what its template denotes there.
pub(crate) struct MacroSite<'a> {
    /// `resolveGlobalName` at the place, the constant of the macro's own parser included
    /// (`elabMacro` elaborates its `syntax` before its `macro_rules`, `Lean/Elab/Macro.lean`, lines
    /// 27-41).
    pub(crate) constants: &'a dyn Fn(&Name) -> Found,
    /// Whether the port cannot tell that the constant is, or is no, parser.
    pub(crate) undecided_parser: &'a dyn Fn(&Name) -> bool,
    /// The type of the variable a macro argument binds ([`super::macro_arg::variable_type`]).
    pub(crate) variable: &'a dyn Fn(&Syntax) -> Option<VarType>,
    /// The coercions in force there.
    pub(crate) coercions: &'a InForce<'a>,
}

/// The template `body` with the coercions of its place ([`Types::template`]).
fn typed(
    body: Syntax,
    vars: &HashMap<Name, VarType>,
    funcs: &HashMap<Name, Func>,
    site: &MacroSite<'_>,
) -> Result<Syntax, TemplateError> {
    #[cfg(feature = "instrument-faults")]
    if planted::is(planted::Fault::AntiquotTypesNotAsked) {
        return Ok(body);
    }
    let coerce = |from: Option<&Name>, to: &[Name]| coerce(from, to, site.coercions);
    Types {
        vars,
        funcs,
        coerce: &coerce,
    }
    .template(&body)
}

/// **The constants recorded with the identifiers of a template** (`quoteSyntax`,
/// `Lean/Elab/Quotation.lean`, lines 114-130: `resolveGlobalName` where the quotation is
/// elaborated, stored as `preresolved`), for the places whose readers the port has:
///
/// * the parser an item of `syntax`, `macro` or `elab` names (`Lean.Parser.Syntax.cat`;
///   `resolveParserNameCore`, `Lean/Parser/Extension.lean`, lines 794-826, takes a recorded
///   constant of a parser type before the category and everything the place of the use has; real
///   Lean: `p11_item_shadow`, `p11_item_open`; entry S4w-75). A constant of which the port cannot
///   tell whether it is a parser makes the template one that is not instantiated, and so does,
///   here and below, a name Lean may have generated, asked before one is found or where none is
///   (real Lean: `p11_generated_item`, `p11_generated_parser`, `p11_generated_body`; entries
///   S4w-83, S4w-85);
/// * the type and the body of a definition (`resolveName`, `Lean/Elab/Term/TermElabM.lean`: the
///   recorded constants and nothing else, where there are some; real Lean: `p11_template_body`,
///   `p11_template_type`, `p11_template_type_root`; entry S4w-76, read by [`super::pdef::decl`]),
///   and the target of Batteries' `alias` (`preprocessSyntaxAndResolve`; read by
///   [`super::pdef::decl_alias`]; real Lean: `u_template_target`, `u_template`).
///
/// The constant of a category is `Lean.Parser.Category.c`: the identifier `term` does not denote
/// it (or, below an `open Lean.Parser.Category`, denotes a constant of another type), so an item
/// that names a category stays one.
fn recorded_constants(
    body: &Syntax,
    site: &MacroSite<'_>,
) -> Result<HashMap<Name, Denoted>, TemplateError> {
    let k = cmd_kinds();
    let mut out = HashMap::new();
    // With the innermost node whose reader looks at the identifiers below it.
    let mut todo: Vec<(&Syntax, Option<&Name>)> = vec![(body, None)];
    while let Some((stx, reader)) = todo.pop() {
        let Syntax::Node(node) = stx else {
            if let (Syntax::Ident(id), Some(kind)) = (stx, reader) {
                let Found {
                    constants,
                    in_doubt,
                } = (site.constants)(&id.val);
                // A name of a definition for which nothing is found is one of its locals, or a
                // constant Lean generated, which the evaluator does not find at the use either.
                // Then the definition stands in Lean, and here its constant is one the port cannot
                // read: a gap where an attribute reads it and where an item names it, by its name
                // with macro scopes too (real Lean: `p11_unread_item_name`; entry S4w-93).
                let nothing_recorded = constants.is_empty() && k.definitions.contains(kind);
                if in_doubt && !nothing_recorded {
                    return Err(TemplateError::Preresolved(kind.clone()));
                }
                if !constants.is_empty() {
                    out.insert(id.val.clone(), constants);
                }
            }
            continue;
        };
        if stx.is_antiquots() || is_quotation(stx) {
            continue;
        }
        let item = node.kind == k.syntax_cat;
        if let (true, Some(Syntax::Ident(id))) = (item, node.args.first()) {
            let found = (site.constants)(&id.val).constants;
            let undecided =
                |(n, fields): &(Name, Vec<String>)| fields.is_empty() && (site.undecided_parser)(n);
            if found.iter().any(undecided) {
                return Err(TemplateError::Preresolved(k.syntax_cat.clone()));
            }
        }
        let definition = k.definitions.contains(&node.kind);
        let alias = node.kind == *super::pdef::decl_alias::alias_kind();
        for (i, arg) in node.args.iter().enumerate() {
            // Not the `declId` (argument 1), nor the name of an alias (argument 2; its target is
            // argument 4): Lean records there too, and nobody reads it.
            let named = (definition && i != 1) || (alias && i == 4);
            let here = (item || named).then_some(&node.kind);
            todo.push((arg, here.or(reader)));
        }
    }
    Ok(out)
}

/// The first command of the template body that resolves an identifier of the template's own
/// text as a namespace or constant ([`TemplateError::Preresolved`]); antiquotations (the use's
/// syntax, resolved where the macro is used) are not looked into.
fn preresolved_in(body: &Syntax) -> Option<Name> {
    let k = cmd_kinds();
    let mut todo: Vec<(&Syntax, Option<&Name>)> = vec![(body, None)];
    while let Some((stx, inside)) = todo.pop() {
        match stx {
            Syntax::Ident(_) => {
                if let Some(kind) = inside {
                    return Some(kind.clone());
                }
            }
            Syntax::Node(node) => {
                if stx.is_antiquots() || is_quotation(stx) {
                    continue;
                }
                let inside = inside.or_else(|| k.resolving.iter().find(|r| **r == node.kind));
                todo.extend(node.args.iter().map(|a| (a, inside)));
            }
            Syntax::Atom(_) | Syntax::Missing => {}
        }
    }
    None
}

impl Check<'_, '_> {
    /// The checks `quoteSyntax` makes that do not depend on the bindings, and the resolution
    /// of the identifiers of antiquotation terms.
    fn body(&self, stx: &Syntax, res: &mut Resolution) -> Result<(), TemplateError> {
        match stx {
            Syntax::Missing => Err(TemplateError::Missing),
            Syntax::Atom(_) | Syntax::Ident(_) => Ok(()),
            Syntax::Node(_) => {
                if is_quotation(stx) {
                    return Err(TemplateError::NestedQuotation);
                }
                if stx.is_antiquots() {
                    let antiquot = stx.get_canonical_antiquot();
                    if antiquot.is_escaped_antiquot() {
                        return Err(TemplateError::Splice);
                    }
                    let term = antiquot.get_arg(2);
                    if term.is_ident() && self.vars.contains(term.get_id()) {
                        return Ok(());
                    }
                    // A term of the closed set of [`super::macro_eval`].
                    return check_term(term, self.vars, self.resolve, res);
                }
                if stx.is_token_antiquot() || stx.is_antiquot_splice() {
                    return Err(TemplateError::Splice);
                }
                if stx.is_antiquot_suffix_splice() {
                    // Only inside a null node (checked by the parent below).
                    return Err(TemplateError::Splice);
                }
                let in_null = stx.is_of_kind(kinds::null());
                for arg in stx.get_args() {
                    if in_null && arg.is_antiquot_suffix_splice() {
                        let inner = arg.get_arg(0).get_canonical_antiquot();
                        if inner.is_escaped_antiquot() || !inner.is_antiquot() {
                            return Err(TemplateError::Splice);
                        }
                        antiquot_var(inner)?;
                    } else {
                        self.body(arg, res)?;
                    }
                }
                Ok(())
            }
        }
    }
}

/// The pattern variable an antiquotation names: `getAntiquotTerm` (argument 2) must be an
/// identifier.
fn antiquot_var(antiquot: &Syntax) -> Result<&Name, TemplateError> {
    let term = antiquot.get_arg(2);
    if term.is_ident() {
        Ok(term.get_id())
    } else {
        Err(TemplateError::AntiquotTerm(format!("{}", term.get_kind())))
    }
}

/// Where the bindings recorded for an identifier (`preresolved`) are read: the command that
/// resolves the identifiers of the place (`open`, `export`, `attribute`), or none.
#[derive(Clone, Copy)]
struct Reads<'k>(Option<&'k Name>);

impl<'k> Reads<'k> {
    /// The place of argument `i` of a node of kind `node` that stands at `self`: the namespaces of
    /// `open` (`resolveNamespace`, `resolveUniqueNamespace`: `Lean/Elab/Open.lean`; of
    /// `open N (x)`, `hiding` and `renaming` only `N`, the names behind it are looked up as
    /// `N ++ x`, `resolveId`), the namespace of `export N (x)`, the constants of
    /// `attribute [..] x` (`realizeGlobalConst`).
    fn argument(self, k: &'k Kinds, node: &Name, i: usize) -> Reads<'k> {
        let [open, export, attribute] = &k.resolving;
        if *node == k.syntax_cat {
            // The parser another template named (entry S4w-75).
            return Reads((i == 0).then_some(&k.syntax_cat));
        }
        let alias = super::pdef::decl_alias::alias_kind();
        if node == alias {
            // The target of Batteries' `alias` (entry S4w-82). Its new name, argument 2, is taken
            // as written.
            return Reads((i == 4).then_some(alias));
        }
        if node == open {
            Reads(Some(open))
        } else if node == export {
            Reads((i == 1).then_some(export))
        } else if node == attribute {
            Reads((i == 4).then_some(attribute))
        } else if i > 0 && crate::env::context::names_one_namespace_first(node) {
            Reads(None)
        } else {
            self
        }
    }

    /// `value`, which stands for an antiquotation at this place, unless Lean reads there what
    /// another quotation recorded for one of its identifiers. An identifier has macro scopes
    /// exactly when a template wrote it (no source text can: `hasMacroScopes` is the last
    /// component `_hyg` and a number).
    fn holds(self, value: &Syntax) -> Result<(), TemplateError> {
        match self.0 {
            Some(kind) if holds_scoped_ident(value) => {
                Err(TemplateError::Preresolved(kind.clone()))
            }
            _ => Ok(()),
        }
    }
}

/// Whether an identifier with macro scopes stands in `stx`.
fn holds_scoped_ident(stx: &Syntax) -> bool {
    match stx {
        Syntax::Ident(id) => id.val.has_macro_scopes(),
        Syntax::Node(node) => node.args.iter().any(holds_scoped_ident),
        Syntax::Atom(_) | Syntax::Missing => false,
    }
}

struct Quote<'a> {
    binds: &'a HashMap<Name, Syntax>,
    funcs: &'a HashMap<Name, Func>,
    constants: &'a HashMap<Name, Denoted>,
    main_module: &'a Name,
    scope: u64,
    info: SourceInfo,
}

impl Quote<'_> {
    fn bound(&self, antiquot: &Syntax) -> Result<&Syntax, TemplateError> {
        let var = antiquot_var(antiquot)?;
        self.binds
            .get(var)
            .ok_or_else(|| TemplateError::AntiquotTerm(var.to_string()))
    }

    /// The constants recorded with an identifier of the template.
    fn recorded(&self, id: &Name) -> Vec<Preresolved> {
        self.constants
            .get(id)
            .into_iter()
            .flatten()
            .map(|(n, fields)| Preresolved::Decl(n.clone(), fields.clone()))
            .collect()
    }

    /// `quoteSyntax` evaluated with the bindings.
    fn syntax(&self, stx: &Syntax) -> Result<Syntax, TemplateError> {
        self.syntax_at(stx, Reads(None))
    }

    fn syntax_at(&self, stx: &Syntax, reads: Reads<'_>) -> Result<Syntax, TemplateError> {
        match stx {
            Syntax::Missing => Err(TemplateError::Missing),
            Syntax::Ident(id) => Ok(Syntax::ident(
                self.info,
                &id.raw_val,
                add_macro_scope(self.main_module, &id.val, self.scope),
                self.recorded(&id.val),
            )),
            Syntax::Atom(atom) => Ok(Syntax::atom(self.info, &atom.val)),
            Syntax::Node(node) => {
                if stx.is_antiquots() && !stx.get_canonical_antiquot().is_escaped_antiquot() {
                    let antiquot = stx.get_canonical_antiquot();
                    let term = antiquot.get_arg(2);
                    if !term.is_ident() || !self.binds.contains_key(term.get_id()) {
                        // A term of the closed set of [`super::macro_eval`].
                        let kind = antiquot.antiquot_kind().map(|(k, _)| k);
                        let value = eval_antiquot(term, self.binds, self.funcs, kind.as_ref())?;
                        reads.holds(&value)?;
                        return Ok(value);
                    }
                    let value = self.bound(antiquot)?;
                    if value.is_of_kind(kinds::null()) {
                        return Err(TemplateError::BindingShape(
                            antiquot_var(stx.get_canonical_antiquot())?.clone(),
                        ));
                    }
                    reads.holds(value)?;
                    return Ok(value.clone());
                }
                if is_quotation(stx)
                    || stx.is_token_antiquot()
                    || stx.is_antiquot_splice()
                    || stx.is_antiquot_suffix_splice()
                    || stx.is_antiquots()
                {
                    return Err(TemplateError::Splice);
                }
                let in_null = node.kind == *kinds::null();
                let mut args = Vec::with_capacity(node.args.len());
                for (i, arg) in node.args.iter().enumerate() {
                    let reads = reads.argument(cmd_kinds(), &node.kind, i);
                    if in_null && arg.is_antiquot_suffix_splice() {
                        let inner = arg.get_arg(0).get_canonical_antiquot();
                        let value = self.bound(inner)?;
                        reads.holds(value)?;
                        if !value.is_of_kind(kinds::null()) {
                            return Err(TemplateError::BindingShape(antiquot_var(inner)?.clone()));
                        }
                        args.extend(value.get_args().iter().cloned());
                    } else {
                        args.push(self.syntax_at(arg, reads)?);
                    }
                }
                Ok(Syntax::node(SourceInfo::None, node.kind.clone(), args))
            }
        }
    }
}

/// What a command says about the macros and elaborators of command kinds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RuleTargets {
    /// The kinds of the patterns of a `macro_rules` / `elab_rules` command.
    pub kinds: Vec<Name>,
    /// The kinds written as `(kind := k)` in a `macro_rules` / `elab_rules` command, as written:
    /// `resolveSyntaxKind` (`Lean/Elab/Syntax.lean`, line 379) resolves them at the current
    /// namespace ([`resolve_syntax_kind`]).
    pub explicit_kinds: Vec<Name>,
    /// The elaborator attributes of the command (`@[command_elab k]`, `@[macro k]`, also in an
    /// `attribute [...]` command), with the kind as written: `syntaxNodeKindOfAttrParam`
    /// resolves it ([`resolve_syntax_kind`]).
    pub attributes: Vec<AttributeTarget>,
    /// The command adds a macro or an elaborator for a kind that is read neither from the tree
    /// nor from a name (a pattern that is not a node in a quotation that can hold a command, an
    /// attribute without an identifier argument).
    pub unknown: bool,
    /// The rules of [`RuleTargets::kinds`] and [`RuleTargets::explicit_kinds`] are elaborators
    /// (`elab_rules`: entries of `commandElabAttribute`), not macros (`macro_rules`: entries of
    /// `macroAttribute`).
    pub rules_elab: bool,
    /// The `attrKind` of a `macro_rules` / `elab_rules` command (its third argument): the
    /// attribute kind its rules are added with (`elabMacroRulesAux`, `Lean/Elab/MacroRules.lean`;
    /// `elabElabRulesAux`, `Lean/Elab/ElabRules.lean`).
    pub rules_scope: RuleScope,
}

/// The attribute kind a macro or elaborator rule is added with (`Lean.AttributeKind`; the
/// namespace of a scoped one is the current namespace of the command).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum RuleScope {
    /// No keyword: a global entry, exported to importers.
    #[default]
    Global,
    /// `scoped`: exported, in force where the namespace is open.
    Scoped,
    /// `local`: in force in the file only, never exported.
    Local,
}

impl RuleScope {
    /// The scope an `attrKind` node (`Lean.Parser.Term.attrKind`, `optional («scoped» <|>
    /// «local»)`, `Lean/Parser/Term.lean`, line 710) says.
    ///
    /// ```
    /// use oxilean_syntax::command::cmd_macro::RuleScope;
    /// use oxilean_syntax::syntax::Syntax;
    /// assert_eq!(RuleScope::of_attr_kind(&Syntax::Missing), RuleScope::Global);
    /// ```
    pub fn of_attr_kind(attr_kind: &Syntax) -> RuleScope {
        let k = cmd_kinds();
        match attr_kind.get_arg(0).get_args().first() {
            Some(x) if x.is_of_kind(&k.scoped) => RuleScope::Scoped,
            Some(x) if x.is_of_kind(&k.local) => RuleScope::Local,
            _ => RuleScope::Global,
        }
    }
}

/// One elaborator attribute: the kind as written and the namespace `syntaxNodeKindOfAttrParam`
/// tries last (`Lean/Elab/Util.lean`, line 99).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AttributeTarget {
    /// The identifier argument of the attribute.
    pub kind: Name,
    /// `Lean.Parser.Command` for `command_elab` (`Lean/Elab/Command.lean`, line 684), anonymous
    /// for `macro` (`Lean/Elab/Util.lean`, line 135).
    pub default_namespace: Name,
    /// The attribute is a command elaborator attribute (`command_elab`, `builtin_command_elab`),
    /// not a macro attribute.
    pub elab: bool,
    /// The `attrKind` of the attribute instance (`attrInstance := attrKind >> attrParser`).
    pub scope: RuleScope,
}

/// The attributes that add a macro or a command elaborator (`macroAttribute`,
/// `commandElabAttribute`, `Lean/Elab/Util.lean`, `Lean/Elab/Command.lean`), with whether their
/// default parser namespace is the command category's.
const RULE_ATTRIBUTES: [(&str, bool); 4] = [
    ("macro", false),
    ("command_elab", true),
    ("builtin_macro", false),
    ("builtin_command_elab", true),
];

/// The kinds a command gives a macro or an elaborator for ([`RuleTargets`]): the pattern kinds of
/// `macro_rules` / `elab_rules` (`expandMacroRules` / `elabElabRules` take the kind of the
/// first alternative's quotation, and every alternative must have it), their `(kind := k)`, and
/// every elaborator attribute of the tree outside syntax quotations (a quotation is data: its
/// attributes belong to the command it builds).
///
/// ```
/// use oxilean_syntax::command::cmd_macro::rule_targets;
/// use oxilean_syntax::syntax::Syntax;
/// let targets = rule_targets(&Syntax::mk_atom("x"));
/// assert!(targets.kinds.is_empty() && targets.attributes.is_empty() && !targets.unknown);
/// ```
pub fn rule_targets(stx: &Syntax) -> RuleTargets {
    rule_targets_with(stx, true)
}

/// [`rule_targets`], reading the attributes inside syntax quotations too when
/// `quotations_as_data` is `false` (the planted fault `AttributesInQuotations` only).
pub(crate) fn rule_targets_with(stx: &Syntax, quotations_as_data: bool) -> RuleTargets {
    let k = cmd_kinds();
    let mut out = RuleTargets::default();
    let kind = stx.get_kind();
    if kind == k.macro_rules || kind == k.elab_rules {
        out.rules_elab = kind == k.elab_rules;
        // `optional docComment >> optional Term.attributes >> Term.attrKind >> …`
        // (`Lean/Parser/Syntax.lean`, lines 102-125).
        let attr_kind = stx.get_arg(2);
        if attr_kind.is_of_kind(&k.attr_kind) {
            out.rules_scope = RuleScope::of_attr_kind(attr_kind);
        }
        for arg in stx.get_args() {
            // `optKind`: `(kind := k)`.
            if arg.is_of_kind(kinds::null())
                && arg.get_args().first().is_some_and(|a| a.is_token("("))
                && arg.get_arg(1).is_token("kind")
            {
                let id = arg.get_arg(3);
                if id.is_ident() {
                    out.explicit_kinds.push(id.get_id().clone());
                } else {
                    out.unknown = true;
                }
            }
        }
        // `Term.matchAlts` is the last argument of both commands (`"macro_rules" optKind
        // matchAlts`, `"elab_rules" optKind " : " ident (" <= " ident)? matchAlts`).
        if out.explicit_kinds.is_empty() {
            let alts = stx.get_args().last().map(|a| a.get_arg(0).get_args());
            out.kinds = no_kind_rule_kinds(alts.unwrap_or_default());
        }
    }
    rule_attributes(stx, &mut out, quotations_as_data);
    out
}

/// The kinds `expandNoKindMacroRulesAux` (`Lean/Elab/Syntax.lean`, lines 541-555) gives rules
/// for: the kind `k` of the first alternative's quotation (`inferMacroRulesAltKind`, lines
/// 504-510, with a trailing `antiquot` component dropped), the alternatives of kind `k` or
/// `k.antiquot` (`checkRuleKind`, lines 501-502) for it, and the others, as a new command, by
/// the same rule. Lean adds nothing from the level where an alternative is not a single
/// quotation pattern (`throwUnsupportedSyntax`, for every alternative of the level) or where `k`
/// is `choice` ("multiple interpretations"): the levels before it stand.
fn no_kind_rule_kinds(alts: &[Syntax]) -> Vec<Name> {
    // `matchAlt` is `"|" sepBy1 (sepBy1 term ",") "|" " => " rhs`; `matchAltExpr| | $pat:term
    // => $_` matches exactly one pattern.
    let alt_kind = |alt: &Syntax| -> Option<Name> {
        let groups = alt.get_arg(1).get_args();
        let [group] = groups else { return None };
        let [pat] = group.get_args() else { return None };
        // `Syntax.isQuot` and `getQuotContent`.
        quotation_body(pat).map(Syntax::get_kind)
    };
    let mut kinds = Vec::new();
    let mut rest: Vec<Name> = Vec::new();
    for alt in alts {
        match alt_kind(alt) {
            Some(k) => rest.push(k),
            None => return kinds,
        }
    }
    while let Some(first) = rest.first() {
        let k = if first.last_str() == Some("antiquot") {
            first.get_prefix()
        } else {
            first.clone()
        };
        if k == *kinds::choice() {
            break;
        }
        let antiquot = Name::mk_str(&k, "antiquot");
        rest.retain(|a| *a != k && *a != antiquot);
        kinds.push(k);
    }
    kinds
}

/// The planted faults of the searches of this module and of the user-code rule (fix turn 5
/// of package 9 of step S4w): the searches are plain functions of a tree, so the driver sets the fault for its thread
/// at the start of every command ([`planted::set`]).
#[cfg(feature = "instrument-faults")]
pub(crate) mod planted {
    use std::cell::Cell;

    /// A planted fault of the searches.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(crate) enum Fault {
        /// A configuration item is read by its kind.
        ConfigItemsByKind,
        /// The name of an attribute is compared with its macro scopes.
        AttributeNameRaw,
        /// The name of an erased attribute is compared with its macro scopes.
        ErasureNameRaw,
        /// A pattern variable below a quotation is no door.
        PatternBelowQuotation,
        /// A node whose kind ends in `quot` is a quotation.
        QuotByLastComponent,
        /// A `macro` attribute outside the toolchain is no user code in force.
        MacroAttributeNotAsked,
        /// A rule is not asked for the attribute it makes.
        RuleAttributeNotAsked,
        /// Every rule that makes an attribute is an entry, a harmless one too.
        RuleAttributeAlwaysEntry,
        /// A parser attribute is exempt wherever it stands.
        ParserAttributesExemptEverywhere,
        /// An attribute written in no instance is not asked.
        AttributeOutsideInstanceNotAsked,
        /// The content of a node of a user's kind `X.quot` is a command.
        UserQuotKeepsCommand,
        /// A named kind is not looked for among the private kinds.
        PrivateKindsNotTried,
        /// The term of an antiquotation is data like the rest of the quotation.
        AntiquotationTermsAsData,
        /// An attribute below a definition is not asked by the readers of its modifiers.
        AttributesBelowNotAsked,
        /// The word `autoParam` is resolved where it stands, and only outside quotations.
        AutoParamResolved,
        /// A template's identifier denotes what its name, without macro scopes, denotes at the use.
        TemplateNamesAtTheUse,
        /// The type of an antiquotation's term is not compared with its place.
        AntiquotTypesNotAsked,
    }

    thread_local! {
        static FAULT: Cell<Option<Fault>> = const { Cell::new(None) };
    }

    /// Sets the fault of this thread.
    pub(crate) fn set(fault: Option<Fault>) {
        FAULT.with(|f| f.set(fault));
    }

    /// Whether `fault` is set.
    pub(crate) fn is(fault: Fault) -> bool {
        FAULT.with(|f| f.get() == Some(fault))
    }
}

/// Whether the identifier `id` of a `Lean.Parser.Attr.simple` node or of an erasure names the
/// attribute `attr`: Lean erases the macro scopes of an attribute's name before it looks the
/// attribute up, for an addition (`elabAttr`, `Lean/Elab/Attributes.lean`, line 60) and for an
/// erasure (`Lean/Elab/Declaration.lean`, line 306). Real Lean: `t5b_scoped_name`, `t5b_sib`
/// (fix turn 5 of package 9 of step S4w, finding F-2).
pub(crate) fn attribute_name_is(id: &Syntax, attr: &str) -> bool {
    #[cfg(feature = "instrument-faults")]
    if planted::is(planted::Fault::AttributeNameRaw) {
        return id.get_id().eq_str(attr);
    }
    id.get_id().erase_macro_scopes().eq_str(attr)
}

/// A quotation whose attributes are data for the command that holds it: a quotation of the
/// toolchain by its KIND ([`Syntax::is_toolchain_quot`]) or a tactic sequence's
/// (`Lean.Parser.Tactic.quotSeq`); not a user's node whose kind ends in `quot` (finding F-4).
fn is_data_quotation(stx: &Syntax) -> bool {
    stx.is_toolchain_quot()
        || stx.is_of_kind(&Name::from_parts(&["Lean", "Parser", "Tactic", "quotSeq"]))
}

fn rule_attributes(stx: &Syntax, out: &mut RuleTargets, quotations_as_data: bool) {
    let k = cmd_kinds();
    // Each node with the `attrKind` of the attribute instance it is in.
    let mut todo = vec![(stx, RuleScope::Global)];
    while let Some((s, scope)) = todo.pop() {
        // A syntax quotation is data: the attributes written in it are applied by the command
        // the quotation builds, when it is elaborated (a macro's expansion), not by this one.
        if quotations_as_data && is_data_quotation(s) {
            continue;
        }
        if s.is_of_kind(&k.attr_instance) {
            let scope = RuleScope::of_attr_kind(s.get_arg(0));
            todo.extend(s.get_args().iter().map(|a| (a, scope)));
            continue;
        }
        if s.is_of_kind(&k.attr_macro) {
            // `@[macro k]`: a macro for the kind `k`, resolved without a default namespace.
            let ident = s.get_arg(1);
            if ident.is_ident() {
                out.attributes.push(AttributeTarget {
                    kind: ident.get_id().clone(),
                    default_namespace: Name::anonymous(),
                    elab: false,
                    scope,
                });
            } else {
                out.unknown = true;
            }
            continue;
        }
        if s.is_of_kind(&k.attr_simple) {
            let id = s.get_arg(0);
            let attribute = RULE_ATTRIBUTES
                .iter()
                .find(|(a, _)| id.is_ident() && attribute_name_is(id, a));
            if let Some((_, command_namespace)) = attribute {
                // `Attribute.Builtin.getId`: the argument is `(priority <|> ident)?`.
                let arg = s.get_arg(1);
                let ident = arg.get_args().first().filter(|a| a.is_ident());
                match ident {
                    Some(ident) => out.attributes.push(AttributeTarget {
                        kind: ident.get_id().clone(),
                        // The prefix of `Lean.Parser.Command.macro_rules`.
                        default_namespace: if *command_namespace {
                            k.macro_rules.get_prefix()
                        } else {
                            Name::anonymous()
                        },
                        elab: *command_namespace,
                        scope,
                    }),
                    None => out.unknown = true,
                }
            }
        }
        todo.extend(s.get_args().iter().map(|a| (a, scope)));
    }
}

/// `checkSyntaxNodeKindAtNamespaces k currNamespace` followed by `checkSyntaxNodeKind
/// (defaultParserNamespace ++ k)` (`Lean/Elab/Util.lean`, lines 81-105; `resolveSyntaxKind`,
/// `Lean/Elab/Syntax.lean`, line 379, is the first part alone: `default_namespace` `None`):
/// the first of `p ++ k` for the prefixes `p` of the current namespace (longest first), `k`,
/// then `default_namespace ++ k` that is a valid syntax node kind (`is_kind`,
/// `isValidSyntaxNodeKind`). The private-name retry of `checkSyntaxNodeKind` is
/// `resolve_syntax_kind_in`'s, which knows the module.
///
/// ```
/// use oxilean_syntax::command::cmd_macro::resolve_syntax_kind;
/// use oxilean_syntax::name::Name;
/// let is_kind = |n: &Name| n.to_string() == "A.B.c" || n.to_string() == "D.c";
/// let at = |ns: &str, d: Option<&str>| {
///     let d = d.map(Name::dotted);
///     resolve_syntax_kind(&Name::dotted("c"), &Name::dotted(ns), d.as_ref(), &is_kind)
///         .map(|n| n.to_string())
/// };
/// assert_eq!(at("A.B.X", None).as_deref(), Some("A.B.c"));
/// assert_eq!(at("X", None), None);
/// assert_eq!(at("X", Some("D")).as_deref(), Some("D.c"));
/// ```
pub fn resolve_syntax_kind(
    kind: &Name,
    curr_namespace: &Name,
    default_namespace: Option<&Name>,
    is_kind: &dyn Fn(&Name) -> bool,
) -> Option<Name> {
    let mut ns = curr_namespace.clone();
    let at_namespaces = loop {
        if ns.is_anonymous() {
            break is_kind(kind).then(|| kind.clone());
        }
        // `| _ => throwError "failed"`: a numeric component ends the search.
        if ns.last_str().is_none() {
            break None;
        }
        let candidate = ns.append(kind);
        if is_kind(&candidate) {
            break Some(candidate);
        }
        ns = ns.get_prefix();
    };
    if at_namespaces.is_some() {
        return at_namespaces;
    }
    default_namespace
        .map(|d| d.append(kind))
        .filter(|candidate| is_kind(candidate))
}

/// [`resolve_syntax_kind`] in the module `main_module`, with the private-name retry of
/// `checkSyntaxNodeKind` (`Lean/Elab/Util.lean`, lines 81-88): at every step the name itself,
/// then `mkPrivateName env` of it. The kind of a `local syntax (name := k)` is such a private
/// name, and an inner one goes before a public kind further out (`t8_k1`).
pub(crate) fn resolve_syntax_kind_in(
    main_module: &Name,
    kind: &Name,
    curr_namespace: &Name,
    default_namespace: Option<&Name>,
    is_kind: &dyn Fn(&Name) -> bool,
) -> Option<Name> {
    let private = |k: &Name| {
        #[cfg(feature = "instrument-faults")]
        if planted::is(planted::Fault::PrivateKindsNotTried) {
            return None;
        }
        (!is_private_name(k))
            .then(|| mk_private_name(main_module, k))
            .filter(|p| is_kind(p))
    };
    let valid = |k: &Name| is_kind(k) || private(k).is_some();
    let found = resolve_syntax_kind(kind, curr_namespace, default_namespace, &valid)?;
    if is_kind(&found) {
        Some(found)
    } else {
        private(&found)
    }
}

/// Lean's error for a command of a kind with neither a macro nor an elaborator
/// (`elabCommand`, `Lean/Elab/Command.lean`, line 859).
///
/// ```
/// use oxilean_syntax::command::cmd_macro::no_elaborator_message;
/// use oxilean_syntax::name::Name;
/// assert_eq!(
///     no_elaborator_message(&Name::mk_simple("commandY21")),
///     "elaboration function for `commandY21` has not been implemented"
/// );
/// ```
pub fn no_elaborator_message(kind: &Name) -> String {
    format!("elaboration function for `{kind}` has not been implemented")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ident(s: &str) -> Syntax {
        Syntax::mk_ident(Name::dotted(s))
    }

    fn antiquot(kind: &str, var: &str) -> Syntax {
        Syntax::mk_node(
            Name::dotted(&format!("{kind}.antiquot")),
            vec![
                Syntax::mk_atom("$"),
                Syntax::mk_null_node(Vec::new()),
                ident(var),
                Syntax::mk_null_node(Vec::new()),
            ],
        )
    }

    fn macro_arg(var: Option<&str>) -> Syntax {
        let binder = match var {
            Some(v) => vec![ident(v), Syntax::mk_atom(":")],
            None => Vec::new(),
        };
        Syntax::mk_node(
            Name::dotted("Lean.Parser.Command.macroArg"),
            vec![Syntax::mk_null_node(binder), Syntax::mk_atom("stx")],
        )
    }

    /// `macro "mx4 " x:ident " := " v:term : command => `(def $x := $v)`, reduced to the parts
    /// the template reads.
    fn mx4(body: Syntax) -> Syntax {
        mx4_of("Lean.Parser.Command.quot", body)
    }

    fn mx4_of(quot: &str, body: Syntax) -> Syntax {
        let quot = Syntax::mk_node(
            Name::dotted(quot),
            vec![Syntax::mk_atom("`("), body, Syntax::mk_atom(")")],
        );
        let tail = Syntax::mk_node(
            Name::dotted("Lean.Parser.Command.macroTail"),
            vec![
                Syntax::mk_atom(":"),
                ident("command"),
                Syntax::mk_atom("=>"),
                Syntax::mk_node(Name::mk_simple("Rhs"), vec![quot]),
            ],
        );
        let mut args: Vec<Syntax> = (0..7).map(|_| Syntax::mk_null_node(Vec::new())).collect();
        args.push(Syntax::mk_null_node(vec![
            macro_arg(None),
            macro_arg(Some("x")),
            macro_arg(None),
            macro_arg(Some("v")),
            macro_arg(Some("xs")),
        ]));
        args.push(tail);
        Syntax::mk_node(Name::dotted("Lean.Parser.Command.macro"), args)
    }

    fn def_body(name: Syntax, value: Syntax) -> Syntax {
        Syntax::mk_node(Name::dotted("D"), vec![Syntax::mk_atom("def"), name, value])
    }

    fn use_node() -> Syntax {
        Syntax::mk_node(
            Name::mk_simple("mx4"),
            vec![
                Syntax::mk_atom("mx4"),
                ident("genx"),
                Syntax::mk_atom(":="),
                Syntax::mk_node(kinds::num_lit().clone(), vec![Syntax::mk_atom("5")]),
                Syntax::mk_null_node(vec![ident("a"), Syntax::mk_atom(","), ident("b")]),
            ],
        )
    }

    #[test]
    fn antiquotations_take_the_bound_children_and_identifiers_get_the_scope() {
        let body = def_body(antiquot("declId", "x"), antiquot("term.pseudo", "v"));
        let m = CommandMacro::of_macro(&mx4(body)).expect("a macro");
        assert_eq!(m.instantiable(), Ok(()));
        let out = m
            .expand(&use_node(), &Name::mk_simple("M"), 7)
            .expect("expands");
        assert_eq!(out.get_arg(1).get_id(), &Name::mk_simple("genx"));
        assert!(out.get_arg(2).is_of_kind(kinds::num_lit()));
        let quoted = def_body(ident("fixed"), antiquot("term.pseudo", "v"));
        let m = CommandMacro::of_macro(&mx4(quoted)).expect("a macro");
        let out = m
            .expand(&use_node(), &Name::mk_simple("M"), 7)
            .expect("expands");
        assert_eq!(out.get_arg(1).get_id().to_string(), "fixed._@.M._hyg.7");
    }

    #[test]
    fn a_suffix_splice_contributes_the_children_of_the_bound_null_node() {
        let splice = Syntax::mk_node(
            Name::dotted("term.antiquot_suffix_splice"),
            vec![antiquot("term", "xs"), Syntax::mk_atom(",*")],
        );
        let body = Syntax::mk_node(Name::dotted("L"), vec![Syntax::mk_null_node(vec![splice])]);
        let m = CommandMacro::of_macro(&mx4(body)).expect("a macro");
        let out = m
            .expand(&use_node(), &Name::mk_simple("M"), 1)
            .expect("expands");
        assert_eq!(out.get_arg(0).get_num_args(), 3);
        // A plain antiquotation of a variable bound to a null node is a type error in Lean.
        let wrong = Syntax::mk_node(Name::dotted("L"), vec![antiquot("term", "xs")]);
        let m = CommandMacro::of_macro(&mx4(wrong)).expect("a macro");
        assert_eq!(
            m.expand(&use_node(), &Name::mk_simple("M"), 1).err(),
            Some(TemplateError::BindingShape(Name::mk_simple("xs")))
        );
    }

    /// The constants of an identifier are recorded for the places whose readers the port has
    /// (S4w-75, S4w-76), they reach the expansion, also through a summary, and nothing is said
    /// about a name without a constant.
    #[test]
    fn identifiers_of_a_template_carry_the_constants_of_its_place() {
        let name = |s: &str| Name::dotted(s);
        let site_of = |n: &Name| {
            let known = ["zzitem", "P", "v", "f", "behind"]
                .iter()
                .any(|k| n.eq_str(k));
            let full = Name::dotted(&format!("A.{n}"));
            Found {
                constants: Vec::from_iter(known.then(|| (full, Vec::new()))),
                in_doubt: ["behind", "missed"].iter().any(|k| n.eq_str(k)),
            }
        };
        let read = |body: Syntax, undecided: bool| {
            let site = MacroSite {
                constants: &site_of,
                undecided_parser: &|_| undecided,
                variable: &|_| Some(VarType::Token),
                coercions: &InForce {
                    instance: &|_| crate::command::coercions::Force::No,
                    compat: true,
                },
            };
            let m = CommandMacro::of_macro_at(&mx4(body), &|_| Ok(Vec::new()), Some(&site));
            m.expect("a macro")
        };
        let recorded = |stx: &Syntax| match stx {
            Syntax::Ident(id) => super::super::pdef::decl::recorded_with(id),
            _ => Vec::new(),
        };
        let of = |n: &str| vec![(name(n), Vec::new())];
        let item = |id: &str| {
            let prec = Syntax::mk_null_node(Vec::new());
            Syntax::mk_node(name("Lean.Parser.Syntax.cat"), vec![ident(id), prec])
        };
        let expand = |m: &CommandMacro| {
            m.expand(&use_node(), &Name::mk_simple("M"), 7)
                .expect("expands")
        };
        let syntax = |id: &str| Syntax::mk_node(name("L"), vec![item(id), ident("v")]);
        let m = read(syntax("zzitem"), false);
        for m in [&m, &CommandMacro::of_record(&m.record())] {
            let out = expand(m);
            assert_eq!(recorded(out.get_arg(0).get_arg(0)), of("A.zzitem"));
            // No reader of the port looks at another identifier.
            assert!(recorded(out.get_arg(1)).is_empty());
        }
        // A category is no constant of its name.
        let out = expand(&read(syntax("term"), true));
        assert!(recorded(out.get_arg(0).get_arg(0)).is_empty());
        // Whether the constant is a parser is in doubt.
        assert!(matches!(
            read(syntax("zzitem"), true).instantiable(),
            Err(TemplateError::Preresolved(_))
        ));
        // Lean may have found a constant it generated (S4w-83, S4w-85): the reader is named.
        let refused_in = |body: Syntax| match read(body, false).instantiable() {
            Err(TemplateError::Preresolved(kind)) => kind.to_string(),
            other => panic!("{other:?}"),
        };
        for id in ["behind", "missed"] {
            assert_eq!(refused_in(syntax(id)), "Lean.Parser.Syntax.cat");
        }
        // The type and the value of a definition; not its own name.
        let def_of = |kind: &str, value: &str| {
            let sig = Syntax::mk_node(name("S"), vec![ident("P")]);
            Syntax::mk_node(
                name(kind),
                vec![Syntax::mk_atom("def"), ident("f"), sig, ident(value)],
            )
        };
        let def = |kind: &str| def_of(kind, "v");
        let out = expand(&read(def("Lean.Parser.Command.definition"), true));
        assert!(recorded(out.get_arg(1)).is_empty());
        assert_eq!(recorded(out.get_arg(2).get_arg(0)), of("A.P"));
        assert_eq!(recorded(out.get_arg(3)), of("A.v"));
        let out = expand(&read(def("Lean.Parser.Command.theorem"), true));
        assert!(recorded(out.get_arg(3)).is_empty());
        // Nothing found: a local, or a name the evaluator rejects.
        let definition = "Lean.Parser.Command.definition";
        assert_eq!(refused_in(def_of(definition, "behind")), definition);
        let out = expand(&read(def_of(definition, "missed"), true));
        assert!(recorded(out.get_arg(3)).is_empty());
        // The target of an `alias`; not its name.
        let atom = |s: &str| Syntax::mk_atom(s);
        let alias = vec![
            Syntax::mk_null_node(Vec::new()),
            atom("alias"),
            ident("f"),
            atom(":="),
            ident("v"),
        ];
        let alias = Syntax::mk_node(super::super::pdef::decl_alias::alias_kind().clone(), alias);
        let out = expand(&read(alias, true));
        assert!(recorded(out.get_arg(2)).is_empty());
        assert_eq!(recorded(out.get_arg(4)), of("A.v"));
    }

    /// S4w-62: a user's node whose kind ends in `quot` is a term without an elaborator, and no
    /// template.
    #[test]
    fn the_right_side_is_a_quotation_by_its_kind() {
        let of = |quot: &str| {
            let text = mx4_of(quot, def_body(ident("a"), ident("b")));
            let m = CommandMacro::of_macro(&text).expect("a macro");
            m.instantiable()
        };
        assert_eq!(of("Lean.Parser.Term.quot"), Ok(()));
        assert!(of("Zz.quot").is_err());
    }

    #[test]
    fn what_the_template_does_not_instantiate_is_named() {
        let nested = Syntax::mk_node(
            Name::dotted("antiquotNestedExpr"),
            vec![Syntax::mk_atom("("), ident("e"), Syntax::mk_atom(")")],
        );
        let bad = Syntax::mk_node(
            Name::dotted("term.antiquot"),
            vec![
                Syntax::mk_atom("$"),
                Syntax::mk_null_node(Vec::new()),
                nested,
                Syntax::mk_null_node(Vec::new()),
            ],
        );
        let m = CommandMacro::of_macro(&mx4(bad)).expect("a macro");
        assert!(matches!(
            m.instantiable(),
            Err(TemplateError::AntiquotTerm(_))
        ));
        let inner = Syntax::mk_node(
            Name::dotted("Lean.Parser.Term.quot"),
            vec![Syntax::mk_atom("`("), ident("a"), Syntax::mk_atom(")")],
        );
        let m = CommandMacro::of_macro(&mx4(inner)).expect("a macro");
        assert_eq!(m.instantiable(), Err(TemplateError::NestedQuotation));
        let m = CommandMacro::of_macro(&mx4(ident("a"))).expect("a macro");
        let short = Syntax::mk_node(Name::mk_simple("mx4"), Vec::new());
        assert_eq!(
            m.expand(&short, &Name::mk_simple("M"), 1).err(),
            Some(TemplateError::Arity {
                expected: 5,
                found: 0
            })
        );
    }

    #[test]
    fn rule_targets_read_pattern_kinds_and_attributes() {
        let pat = Syntax::mk_node(
            Name::dotted("Lean.Parser.Term.quot"),
            vec![
                Syntax::mk_atom("`("),
                Syntax::mk_node(Name::mk_simple("termSx1_"), Vec::new()),
                Syntax::mk_atom(")"),
            ],
        );
        let alt = Syntax::mk_node(
            Name::mk_simple("Alt"),
            vec![
                Syntax::mk_atom("|"),
                Syntax::mk_null_node(vec![Syntax::mk_null_node(vec![pat])]),
                Syntax::mk_atom("=>"),
                ident("rhs"),
            ],
        );
        let rules = Syntax::mk_node(
            Name::dotted("Lean.Parser.Command.macro_rules"),
            vec![
                Syntax::mk_null_node(Vec::new()),
                Syntax::mk_node(
                    Name::mk_simple("Alts"),
                    vec![Syntax::mk_null_node(vec![alt])],
                ),
            ],
        );
        let t = rule_targets(&rules);
        assert_eq!(t.kinds, vec![Name::mk_simple("termSx1_")]);
        assert!(!t.unknown);
        let attr = Syntax::mk_node(
            Name::dotted("Lean.Parser.Attr.simple"),
            vec![ident("command_elab"), Syntax::mk_null_node(Vec::new())],
        );
        let decl = Syntax::mk_node(Name::dotted("D"), vec![attr]);
        assert!(rule_targets(&decl).unknown);
    }

    fn alt_of(body: Syntax) -> Syntax {
        let pat = Syntax::mk_node(
            Name::dotted("Lean.Parser.Term.quot"),
            vec![Syntax::mk_atom("`("), body, Syntax::mk_atom(")")],
        );
        Syntax::mk_node(
            Name::mk_simple("Alt"),
            vec![
                Syntax::mk_atom("|"),
                Syntax::mk_null_node(vec![Syntax::mk_null_node(vec![pat])]),
                Syntax::mk_atom("=>"),
                ident("rhs"),
            ],
        )
    }

    #[test]
    fn no_kind_rules_follow_lean_levels() {
        let node = |k: &str| Syntax::mk_node(Name::mk_simple(k), Vec::new());
        // Two kinds: two levels, both with rules.
        let alts = [alt_of(node("a")), alt_of(node("b")), alt_of(node("a"))];
        assert_eq!(
            no_kind_rule_kinds(&alts),
            vec![Name::mk_simple("a"), Name::mk_simple("b")]
        );
        // `choice` at the second level: the first level stands.
        let choice = Syntax::mk_node(kinds::choice().clone(), vec![node("c"), node("d")]);
        let alts = [alt_of(node("a")), alt_of(choice.clone())];
        assert_eq!(no_kind_rule_kinds(&alts), vec![Name::mk_simple("a")]);
        // `choice` first: nothing.
        assert!(no_kind_rule_kinds(&[alt_of(choice)]).is_empty());
        // A pattern that is not a quotation anywhere: nothing.
        let not_quot = Syntax::mk_node(
            Name::mk_simple("Alt"),
            vec![
                Syntax::mk_atom("|"),
                Syntax::mk_null_node(vec![Syntax::mk_null_node(vec![ident("x")])]),
                Syntax::mk_atom("=>"),
                ident("rhs"),
            ],
        );
        assert!(no_kind_rule_kinds(&[alt_of(node("a")), not_quot]).is_empty());
        // An attribute with an identifier is resolved later, not unknown.
        let attr = Syntax::mk_node(
            Name::dotted("Lean.Parser.Attr.simple"),
            vec![
                ident("command_elab"),
                Syntax::mk_null_node(vec![ident("check")]),
            ],
        );
        let t = rule_targets(&Syntax::mk_node(Name::dotted("D"), vec![attr]));
        assert!(!t.unknown);
        assert_eq!(t.attributes.len(), 1);
        assert_eq!(t.attributes[0].kind, Name::mk_simple("check"));
    }
}
