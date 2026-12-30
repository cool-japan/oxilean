//! The sites that conclude from the absence of a name, the rules that doubt it, the hits, and the
//! kinds of declarations with their lists.

use super::*;

/// The site that concludes from the absence of a name (step S4v, section 2): which question of
/// Lean's the port answers with "absent".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[non_exhaustive]
pub enum AbsentSite {
    /// A new declaration name is taken as free (`checkNotAlreadyDeclared`): `syntax (name :=
    /// …)` and the forms that expand to it, syntax abbreviations.
    DeclName,
    /// A namespace test (`open`, `export`, `open … in`).
    Namespace,
    /// An identifier of a macro's term antiquotation that resolves to nothing (finding B1 of
    /// the S4b review).
    MacroIdent,
    /// A candidate the resolution of a parser name passes over (`resolveParserNameCore`,
    /// `Lean/Parser/Extension.lean:794-825`; finding B-F1), and one passed over for an identifier
    /// of a definition the evaluator gives a value (`resolveGlobalName`; step S4w, part B, entry
    /// S4w-100).
    ParserName,
    /// A generated kind name taken as the first free one (`mkUnusedBaseName`,
    /// `Lean/Elab/Util.lean:230-241`; findings A-F4, B-F2).
    KindName,
    /// The name of a parser definition taken as free (`checkNotAlreadyDeclared` through
    /// `mkDeclName`, `Lean/Elab/DeclModifiers.lean:29-50`; findings B-F3, A-F7).
    ParserDef,
    /// The identifier of `open N hiding x`, `open N renaming x → y`, `open N (x)`
    /// (`resolveId`, `Lean/Elab/Open.lean:39-44`; finding B-F5).
    OpenId,
    /// The name of Batteries' `alias name := target` of a description constant taken as free
    /// (`mkDeclName` and `checkNotAlreadyDeclared`, `Batteries/Tactic/Alias.lean:190,208`;
    /// step S4v, fourth run: real Lean `batteries_alias/use/u_gen_*.lean`).
    AliasName,
    /// The name of a declaration whose members the tracker enters (its constructors, fields,
    /// projections: `ContextTracker::register_declarations` of `env::context`): Lean refuses
    /// the declaration at `mkDeclName` (`checkNotAlreadyDeclared`,
    /// `Lean/Elab/DeclModifiers.lean:29-55`; `checkIfShadowingStructureField`, `:256-264`)
    /// when the name was generated, is reserved or is an inherited field, and then none of its
    /// members exists (step S4v, fourth run: real Lean `pl_gen_trkfield`, `pl_gen_trkrec`,
    /// `pl_gen_trkreserved`).
    Declaration,
}

/// Which part of the predicate holds (step S4v): the rule of section 3.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[non_exhaustive]
pub enum DoubtRule {
    /// Rules (a) to (d): a generator of the file or of a module outside the toolchain.
    Generated,
    /// Rule (e): a reserved name (`isReservedName`, `Lean/ResolveName.lean:69-70`) below a
    /// constant, whose predicate the port cannot evaluate (finding A-F1).
    Reserved,
    /// Rule (f): a name below a constant a declaring attribute or command of the file or of a
    /// module outside the toolchain was applied to (`attribute [ext]`, `deriving instance`;
    /// findings A-F2, A-F5).
    Touched,
    /// Rule (g): a flattened field of a toolchain structure, which Lean refuses as a
    /// declaration name (`checkIfShadowingStructureField`; finding A-F3; since the third run
    /// read from the shipped structure table).
    InheritedField,
    /// The other form of a declaration name (third run of step S4v, third instance):
    /// `checkNotAlreadyDeclared` also refuses a public name whose private form
    /// `mkPrivateName env declName` exists or is reserved, and a private name whose user name
    /// exists (`Lean/Elab/DeclModifiers.lean:44-55`). A hit found by asking that other form
    /// (real Lean: `pl_gen_privconst`, `pl_gen_privgen`, `pl_gen_privmatch`, `pl_gen_privrev`).
    PrivateForm,
    /// A companion of a definition stands (step S4w, part B, entry S4w-101): Lean refuses the
    /// definition `f` where `f.eq_1`, `f.eq_def` or `f.eq_unfold` is a constant
    /// (`ensureEqnReservedNamesAvailable`, `Lean/Meta/Eqns.lean:89-92`), and a recursion where
    /// `f.induct` or `f.mutual_induct` is one. The name itself is free;
    /// real Lean: `p11_doubt_eq_1_unread`, `p11_doubt_eq_1_syntax`, `p11_doubt_eq_1_plain`.
    EqnCompanion,
    /// Lean refuses the declaration, or may, by what its text shows (step S4w, part B, entries
    /// S4w-104 to S4w-106, S4w-108): `protected` outside every namespace, a universe name written
    /// twice, already declared (also by the binders of a `variable`) or unused. The port holds the
    /// constant, Lean does not; real Lean: `p11_refused_protected`, `p11_refused_universe`,
    /// `p11_refused_variable`. Also a template with a level that is written with `hygiene` off:
    /// such a `variable` can come from it.
    RefusedHeader,
    /// A second declaration of a name the FILE, or (seventh run) a module read from its
    /// text, declared before (sixth run of step S4v, point 3). Lean refuses a declaration whose name exists (`checkNotAlreadyDeclared`,
    /// `Lean/Elab/DeclModifiers.lean:29-55`), but the port holds the first declaration
    /// whether Lean accepted it or refused it (a field written twice, …: the presence
    /// class), so the text does not show which of the two Lean holds:
    /// the named gap. A name a module of the TOOLCHAIN declares is certain (shipped data)
    /// and stays Lean's refusal. Real Lean: `pl_gen_redecl`, `pl_gen_redeclpfield`,
    /// `pl_gen_redeclcat` (the second declaration accepted), `pl_gen_refstruct`,
    /// `pl_gen_pdef2`, `pl_gen_catquot` (the second refused), `pl_gen_redeclimp` (the
    /// control).
    Redeclared,
    /// Clause W6 of rule R-10 (step S4w, package 10): the command declares a constant, or Lean
    /// declares one below it, under a name joined from two names that BOTH have macro scopes.
    /// Lean's `Name.append` gives the anonymous name there (`Init/Prelude.lean:5919-5934`): the
    /// constant is anonymous, what lands below it stands at the root, and a second one is refused
    /// (real Lean: `c10_anon_*`, `p10_w6_*`).
    JoinedScopes,
}

/// One conclusion from absence on a name the predicate calls possibly generated.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DoubtHit {
    /// The name (or namespace) in doubt.
    pub name: Name,
    /// `true` for a namespace test.
    pub namespace: bool,
    /// The generator that may have made it (section 1), with the command or module.
    pub generator: String,
    /// The site that concluded from the absence (step S4v).
    pub site: AbsentSite,
    /// The rule that holds (step S4v).
    pub rule: DoubtRule,
}

/// **The kind of a declared constant** (step S4v, third run, item 1): the declaration command
/// that made it, read from the command's syntax kind (`Lean.Parser.Command.declaration` and
/// the kind of its second child, `Lean/Parser/Command.lean`). Rule (a) asks the list of the
/// kind (the crate-private `definition_component_generated` and
/// `inductive_component_generated`) instead of
/// doubting every lowercase component. Recorded for the declaration's own constant only: a
/// constructor, a field, a constant of a syntax-declaring command or of a macro has no kind
/// here and keeps the wide rule (each declaration of a `mutual` block has its own kind).
///
/// ```
/// use oxilean_syntax::env::generated::DeclKind;
/// let kind = DeclKind::of_declaration_kind("Lean.Parser.Command.theorem");
/// assert_eq!(kind, Some(DeclKind::Theorem));
/// assert_eq!(DeclKind::of_declaration_kind("Lean.Parser.Command.mutual"), None);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum DeclKind {
    /// `def` (`Lean.Parser.Command.definition`).
    Definition,
    /// `theorem`.
    Theorem,
    /// `abbrev`.
    Abbrev,
    /// `opaque`.
    Opaque,
    /// `axiom`.
    Axiom,
    /// `instance` with a written name.
    Instance,
    /// `inductive` (`coinductive` is another syntax kind and has no kind here: the wide
    /// rule).
    Inductive,
    /// `class inductive`.
    ClassInductive,
    /// `structure` / `class` (with or without parents: [`GeneratedDoubt::note_parentless`]
    /// and [`GeneratedDoubt::note_extending`] say which).
    Structure,
}

impl DeclKind {
    /// The kind of the declaration whose syntax kind (the second child of
    /// `Lean.Parser.Command.declaration`) is `kind`; `None` for every other command.
    pub fn of_declaration_kind(kind: &str) -> Option<DeclKind> {
        Some(match kind.strip_prefix("Lean.Parser.Command.")? {
            "definition" => DeclKind::Definition,
            "theorem" => DeclKind::Theorem,
            "abbrev" => DeclKind::Abbrev,
            "opaque" => DeclKind::Opaque,
            "axiom" => DeclKind::Axiom,
            "instance" => DeclKind::Instance,
            "inductive" => DeclKind::Inductive,
            "classInductive" => DeclKind::ClassInductive,
            "structure" => DeclKind::Structure,
            _ => return None,
        })
    }

    /// Rule (a)'s list of the kind: can a generator have made the lowercase component `s`
    /// right below a constant of this kind? `None`: the kind has no list of its own here (a
    /// structure: the closed list of entry 4 where it has no parents, every component where
    /// it has).
    pub(super) fn component_generated(self, s: &str) -> Option<bool> {
        match self {
            DeclKind::Definition
            | DeclKind::Theorem
            | DeclKind::Abbrev
            | DeclKind::Opaque
            | DeclKind::Axiom
            | DeclKind::Instance => Some(definition_component_generated(s)),
            DeclKind::Inductive | DeclKind::ClassInductive => {
                Some(inductive_component_generated(s))
            }
            DeclKind::Structure => None,
        }
    }
}
