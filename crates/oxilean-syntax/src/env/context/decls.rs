//! The namespaces that declarations register.
//!
//! Lean registers namespaces for a declaration in two places: `expandNamespacedDeclaration`
//! (`Elab/Declaration.lean`) turns `def A.B.c` into `namespace A.B … end A.B`, which registers
//! `A` and `A.B` under the current namespace like any `namespace` (unless the name starts with
//! `_root_`); and `addDecl` calls `registerNamePrefixes` (`AddDecl.lean`) on the declared name:
//! every proper prefix made of string components, unless the last component starts with `_`.
//! A structure-like type (`structure`, `class`, `inductive`, `class inductive`, `coinductive`,
//! `class abbrev`) declares constants inside its own name (`Foo.mk`, `Foo.rec`), so `Foo` itself
//! becomes a namespace.
//!
//! [`declared_names`] reads the names **as written** from a command's tree; it is a port of
//! `collectDecls` of the gold dump's tool (`gold-tools-v2/Main.lean`), which covers the
//! declaration commands of the corpus. A [`DeclRegistration`] says what they register; the
//! library has Lean's rule only ([`LeanRegistration`]), and a caller with another rule (the gold
//! dump's scoped mode replaces declarations by placeholders) passes its own.

use super::ElabIssue;
use crate::name::{Name, NameView};
use crate::syntax::Syntax;
use std::sync::OnceLock;

/// Whether a declaration declares a type whose constants live in its namespace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StructureLike {
    /// No (a definition, theorem, instance, axiom, …).
    No,
    /// `structure`, `class`, `inductive`, `class inductive`, `coinductive`.
    Type,
    /// `class abbrev` (a class, but not one of the keywords of the gold tool's placeholders).
    ClassAbbrev,
}

/// A name a declaration command introduces, as written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeclaredName {
    /// The name as written (with `_root_` if written so); anonymous for an instance without a
    /// name (Lean generates one in the current namespace).
    pub name: Name,
    /// Whether it is a structure-like type.
    pub structure_like: StructureLike,
    /// Whether `expandNamespacedDeclaration` applies to the command (`isNamedDecl`, or an
    /// `instance` with a name): `def A.b` is elaborated as `namespace A def b end A`.
    /// `coinductive` and the commands that add their declaration directly (`alias`) do not.
    pub namespaced: bool,
    /// The `private` modifier was written (the constant is `mkPrivateName env name`).
    pub private: bool,
    /// The `public` modifier was written (in a `module` file outside a `public section` the
    /// constant is private without it: [`Visibility::is_inferred_public`]).
    pub public: bool,
    /// The `protected` modifier was written.
    pub protected: bool,
    /// The constants the declaration adds inside its own name that the tree names: the
    /// constructors of an inductive type (`| c …`), the constructor (`c ::`, else `mk`) and the
    /// fields of a structure or class. Constants Lean generates besides (recursors, `toParent`
    /// projections, equation lemmas) are not here.
    pub members: Vec<Member>,
}

/// A constant declared inside the name of a type: `T.name`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    /// The last component(s), as written.
    pub name: Name,
    /// The `private` modifier was written on it.
    pub private: bool,
    /// The `protected` modifier was written on it.
    pub protected: bool,
}

/// `Visibility` (`Lean/Elab/DeclModifiers.lean`, lines 58-60): the visibility modifier
/// written on a declaration, or none.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Visibility {
    /// No modifier: the visibility comes from the scope.
    #[default]
    Regular,
    /// `private`.
    Private,
    /// `public`.
    Public,
}

impl Visibility {
    /// `Visibility.isInferredPublic` (`Lean/Elab/DeclModifiers.lean`, lines 84-85): with
    /// exporting on (a `public section`: `elabDeclaration` runs `withExporting (isExporting :=
    /// scope.isPublic)`, `Lean/Elab/Declaration.lean`, line 162) or in a file that is not a
    /// `module`, everything but `private` is public; otherwise only `public` is
    /// (`applyVisibility`, line 247: the others get `mkPrivateName`).
    ///
    /// ```
    /// use oxilean_syntax::env::context::Visibility;
    /// assert!(!Visibility::Regular.is_inferred_public(false, true));
    /// assert!(Visibility::Regular.is_inferred_public(true, true));
    /// assert!(Visibility::Regular.is_inferred_public(false, false));
    /// assert!(Visibility::Public.is_inferred_public(false, true));
    /// assert!(!Visibility::Private.is_inferred_public(true, true));
    /// ```
    pub fn is_inferred_public(self, is_exporting: bool, is_module: bool) -> bool {
        if is_exporting || !is_module {
            self != Visibility::Private
        } else {
            self == Visibility::Public
        }
    }

    /// The visibility of an `optional visibility` node (`elabVisibility`, lines 91-118).
    fn of_optional(stx: &Syntax) -> Visibility {
        let k = decl_kinds();
        match stx.get_args().first() {
            Some(v) if v.is_of_kind(&k.private) => Visibility::Private,
            Some(v) if v.is_of_kind(&k.public) => Visibility::Public,
            _ => Visibility::Regular,
        }
    }
}

/// Which namespaces declaring a name registers. The library has Lean's rule,
/// [`LeanRegistration`]; a caller passes another rule to [`super::ContextTracker::new`] when the
/// declarations were not elaborated by Lean's elaborator.
pub trait DeclRegistration: Send + Sync + std::fmt::Debug {
    /// The namespaces declaring `d` in the current namespace `curr` registers, in Lean's order
    /// (each may already be one; the caller adds what is new).
    fn namespaces_of(&self, curr: &Name, d: &DeclaredName, out: &mut dyn FnMut(&Name));
}

/// Real Lean's rule (mode N, and the gold dump's `full` mode): `expandNamespacedDeclaration` and
/// `registerNamePrefixes` of the declared name; for a structure-like type the prefixes of the
/// constants it declares inside its own name (`Foo.mk`, `Foo.casesOn`), that is its name too.
/// Names that only generated declarations have are not known (module documentation).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LeanRegistration;

/// `isNamespaceName`: a non-anonymous name of string components only.
pub fn is_namespace_name(n: &Name) -> bool {
    match n.view() {
        NameView::Str(p, _) => p.is_anonymous() || is_namespace_name(p),
        _ => false,
    }
}

/// `registerNamePrefixes` (without the private-name step: the names here are user names): the
/// proper prefixes of `name` that are namespace names, innermost first, unless the last
/// component starts with `_`.
pub fn name_prefixes(name: &Name, out: &mut dyn FnMut(&Name)) {
    if let NameView::Str(_, s) = name.view() {
        if s.starts_with('_') {
            return;
        }
        let mut current = name.clone();
        while let NameView::Str(p, _) = current.view() {
            let p = p.clone();
            if !is_namespace_name(&p) {
                break;
            }
            out(&p);
            current = p;
        }
    }
}

/// The scopes `addScopes header true` opens under `curr`: `curr.h₁`, `curr.h₁.h₂`, … (none when
/// a component is numeric: `addScopes` throws `invalid scope` before adding anything).
pub fn scope_names(curr: &Name, header: &Name, out: &mut dyn FnMut(&Name)) {
    if !is_namespace_name(header) {
        return;
    }
    let mut ns = curr.clone();
    for c in header.components() {
        if let crate::name::NameComponent::Str(s) = c {
            ns = Name::mk_str(&ns, s);
            out(&ns);
        }
    }
}

/// The full name of the declared name `d` in the current namespace `curr`: `_root_` removed, or
/// `curr ++ name` (`mkDeclName`); `None` for an instance without a name.
pub fn full_declared_name(curr: &Name, d: &DeclaredName) -> Option<Name> {
    if d.name.is_anonymous() {
        return None;
    }
    let root = Name::mk_simple("_root_");
    Some(if root.is_prefix_of(&d.name) {
        d.name.replace_prefix(&root, &Name::anonymous())
    } else {
        curr.append(&d.name)
    })
}

impl DeclRegistration for LeanRegistration {
    fn namespaces_of(&self, curr: &Name, d: &DeclaredName, out: &mut dyn FnMut(&Name)) {
        let Some(full) = full_declared_name(curr, d) else {
            // The generated name of an instance lives in the current namespace.
            name_prefixes(&Name::mk_str(curr, "inst"), out);
            return;
        };
        if d.namespaced {
            // `expandNamespacedDeclaration`: `namespace pre … end pre` around the declaration,
            // for the name a macro's template declares too, whose scopes stay on the short name
            // (step S4w, part B, entry S4w-74; real Lean: `p11_scope_template`).
            if let Some((pre, _)) = declared_namespace(&d.name) {
                scope_names(curr, &pre, out);
            }
        }
        name_prefixes(&full, out);
        if d.structure_like != StructureLike::No && is_namespace_name(&full) {
            name_prefixes(&Name::mk_str(&full, "mk"), out);
        }
    }
}

struct DeclKinds {
    declaration: Name,
    abbrev: Name,
    definition: Name,
    theorem: Name,
    opaque: Name,
    axiom: Name,
    instance: Name,
    inductive: Name,
    coinductive: Name,
    class_inductive: Name,
    structure: Name,
    lemma: Name,
    class_abbrev: Name,
    alias: Name,
    alias_lr: Name,
    initialize: Name,
    named_name: Name,
    syntax_abbrev: Name,
    attr_kind: Name,
    local: Name,
    syntax_defining: Vec<Name>,
    notation: Name,
    mixfix: Name,
    attribute: Name,
    private: Name,
    public: Name,
    notation3: Name,
    ctor: Name,
    struct_ctor: Name,
    struct_fields: Name,
    field_binders: [Name; 4],
}

fn decl_kinds() -> &'static DeclKinds {
    static KINDS: OnceLock<DeclKinds> = OnceLock::new();
    KINDS.get_or_init(|| {
        let c = |s: &str| Name::dotted(&format!("Lean.Parser.Command.{s}"));
        DeclKinds {
            declaration: c("declaration"),
            abbrev: c("abbrev"),
            definition: c("definition"),
            theorem: c("theorem"),
            opaque: c("opaque"),
            axiom: c("axiom"),
            instance: c("instance"),
            inductive: c("inductive"),
            coinductive: c("coinductive"),
            class_inductive: c("classInductive"),
            structure: c("structure"),
            lemma: Name::mk_simple("lemma"),
            class_abbrev: c("classAbbrev"),
            alias: Name::dotted("Batteries.Tactic.Alias.alias"),
            alias_lr: Name::dotted("Batteries.Tactic.Alias.aliasLR"),
            initialize: c("initialize"),
            named_name: c("namedName"),
            syntax_abbrev: c("syntaxAbbrev"),
            attr_kind: Name::dotted("Lean.Parser.Term.attrKind"),
            local: Name::dotted("Lean.Parser.Term.local"),
            syntax_defining: vec![
                c("notation"),
                c("mixfix"),
                c("syntax"),
                c("syntaxAbbrev"),
                c("macro"),
                c("elab"),
                c("binderPredicate"),
                Name::dotted("Mathlib.Notation3.notation3"),
            ],
            notation: c("notation"),
            mixfix: c("mixfix"),
            attribute: c("attribute"),
            private: c("private"),
            public: c("public"),
            notation3: Name::dotted("Mathlib.Notation3.notation3"),
            ctor: c("ctor"),
            struct_ctor: c("structCtor"),
            struct_fields: c("structFields"),
            field_binders: [
                c("structSimpleBinder"),
                c("structExplicitBinder"),
                c("structImplicitBinder"),
                c("structInstBinder"),
            ],
        }
    })
}

/// The identifier of a `declId` (or the identifier itself).
/// The visibility and `protected` of a `declModifiers` node.
fn modifier_flags(modifiers: &Syntax) -> (Visibility, bool) {
    let visibility = Visibility::of_optional(modifiers.get_arg(2));
    (visibility, !modifiers.get_arg(3).get_args().is_empty())
}

/// The members of a type declaration `d` (`inductive`, `class inductive`, `coinductive`,
/// `structure`, `class`): its constructors and fields as the tree names them. Only the
/// declaration's own children, their lists and `structFields` are searched (terms are not).
///
/// The name of a FIELD loses its macro scopes before Lean makes the projection
/// (`expandFields`, `Lean/Elab/Structure.lean`, lines 384-389: `declName := structDeclName ++
/// rawName.eraseMacroScopes`); the name of a constructor keeps them (line 284, and
/// `Lean/Elab/MutualInductive.lean` for the constructors of an inductive type); real Lean:
/// `p11_field_forms` (step S4w, part B, entry S4w-67).
fn members(d: &Syntax, structure: bool) -> Vec<Member> {
    let k = decl_kinds();
    let mut out = Vec::new();
    let mut ctor_given = false;
    fn walk(stx: &Syntax, k: &DeclKinds, out: &mut Vec<Member>, ctor_given: &mut bool) {
        let Syntax::Node(node) = stx else { return };
        let member = |id: &Syntax, modifiers: &Syntax| {
            let (visibility, protected) = modifier_flags(modifiers);
            id.is_ident().then(|| Member {
                name: id.get_id().clone(),
                private: visibility == Visibility::Private,
                protected,
            })
        };
        let field = |id: &Syntax, modifiers: &Syntax| {
            member(id, modifiers).map(|m| Member {
                name: m.name.erase_macro_scopes(),
                ..m
            })
        };
        if node.kind == k.ctor {
            out.extend(member(stx.get_arg(3), stx.get_arg(2)));
        } else if node.kind == k.struct_ctor {
            *ctor_given = true;
            out.extend(member(stx.get_arg(1), stx.get_arg(0)));
        } else if node.kind == k.field_binders[0] {
            out.extend(field(stx.get_arg(1), stx.get_arg(0)));
        } else if k.field_binders[1..].contains(&node.kind) {
            for id in stx.get_arg(2).get_args() {
                out.extend(field(id, stx.get_arg(0)));
            }
        } else if node.kind == *crate::syntax::kinds::null() || node.kind == k.struct_fields {
            for a in &node.args {
                walk(a, k, out, ctor_given);
            }
        }
    }
    if let Syntax::Node(node) = d {
        for a in &node.args {
            walk(a, k, &mut out, &mut ctor_given);
        }
    }
    if structure && !ctor_given {
        out.push(Member {
            name: Name::mk_simple("mk"),
            private: false,
            protected: false,
        });
    }
    out
}

/// What step S4v's entry 4 needs of a structure without parents
/// ([`crate::env::generated`], rule (a)'s closed list): the conditional members of the list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ParentlessStructure {
    /// `@[ext]` among the structure's own attributes (`Lean/Elab/Tactic/Ext.lean:121-166`:
    /// `S.ext`, `S.ext_iff`).
    pub ext: bool,
    /// A `deriving` clause (`DecidableEq` on a structure without fields, an enumeration:
    /// `S.ofNat`, `S.ofNat_ctorIdx`, `Lean/Elab/Deriving/DecEq.lean:232,259`).
    pub deriving: bool,
}

/// Step S4v, entry 4: the command declares a `structure` or `class` (`Lean.Parser.Command.structure`,
/// both keywords) with an empty `extends` slot (`structure` = `structureTk|classTk, declId,
/// optDeclSig, optional extends, optional (where ctor? structFields), optDeriving`), whose fields
/// section holds only the field forms the tracker's member extraction reads (so that every
/// field and the constructor are entered as members). `None` for every other command:
/// `inductive`, `class inductive`, `coinductive`, `class abbrev` (a class with parents), a
/// structure with parents, a fields section with a child of another kind.
pub fn parentless_structure(stx: &Syntax) -> Option<ParentlessStructure> {
    structure_conditionals(stx, false)
}

/// A `structure` / `class` command as written (third run of step S4v, item 2): what the port
/// of Lean's parent handling ([`crate::env::structure_parents`]) reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WrittenStructure {
    /// The written field names in order (a default-value override `a := v` of an inherited
    /// field included: the elaboration tells it from a new field).
    pub fields: Vec<String>,
    /// The parents of the `extends` clause in order: the written projection name (`extends
    /// h : P`) and the head identifier of the parent type (`None`: a form the port does not
    /// read).
    pub parents: Vec<(Option<String>, Option<Name>)>,
    /// The conditional members of the closed list.
    pub conditional: ParentlessStructure,
}

/// The `structure` / `class` command `stx` with its `extends` clause (`structParent`,
/// `Lean/Parser/Command.lean:306-307`: `atomic(ident " : ")? termParser`) and its fields, under
/// the conditions of [`parentless_structure`] (every field form is one the member extraction
/// reads); `None` for every other command, and when a field or parent name is not a plain
/// one-component identifier.
pub fn written_structure(stx: &Syntax) -> Option<WrittenStructure> {
    let conditional = structure_conditionals(stx, true)?;
    let k = decl_kinds();
    let d = stx.get_arg(1);
    let plain = |id: &Syntax| -> Option<String> {
        let n = id.is_ident().then(|| id.get_id())?;
        (n.is_atomic() && !n.has_macro_scopes())
            .then(|| n.last_str().map(str::to_string))
            .flatten()
    };
    // The fields, in order.
    let mut fields = Vec::new();
    fn field_binders<'a>(t: &'a Syntax, k: &DeclKinds, out: &mut Vec<&'a Syntax>) {
        if t.is_of_kind(&k.struct_fields) {
            out.extend(t.get_arg(0).get_args().iter());
        } else {
            for a in t.get_args() {
                field_binders(a, k, out);
            }
        }
    }
    let mut binders = Vec::new();
    field_binders(d.get_arg(4), k, &mut binders);
    for b in binders {
        if b.is_of_kind(&k.field_binders[0]) {
            fields.push(plain(b.get_arg(1))?);
        } else {
            for id in b.get_arg(2).get_args() {
                fields.push(plain(id)?);
            }
        }
    }
    // The parents, in order.
    let parent_kind = Name::dotted("Lean.Parser.Command.structParent");
    fn parent_nodes<'a>(t: &'a Syntax, kind: &Name, out: &mut Vec<&'a Syntax>) {
        if t.is_of_kind(kind) {
            out.push(t);
        } else {
            for a in t.get_args() {
                parent_nodes(a, kind, out);
            }
        }
    }
    let mut nodes = Vec::new();
    parent_nodes(d.get_arg(3), &parent_kind, &mut nodes);
    let mut parents = Vec::new();
    for t in nodes {
        let name = t.get_arg(0).get_arg(0);
        let name = if t.get_arg(0).is_none() {
            None
        } else {
            Some(plain(name)?)
        };
        parents.push((name, type_head_ident(t.get_arg(1))));
    }
    Some(WrittenStructure {
        fields,
        parents,
        conditional,
    })
}

/// The head identifier of a parent type: `P`, `P a b` (`Lean.Parser.Term.app`), `(P a)`
/// (`paren`), `@P a` (`explicit`), `P.{u} a` (`explicitUniv`); `None` for every other form.
fn type_head_ident(t: &Syntax) -> Option<Name> {
    if t.is_ident() {
        return Some(t.get_id().clone());
    }
    let term = |s: &str| Name::dotted(&format!("Lean.Parser.Term.{s}"));
    if t.is_of_kind(&term("app")) || t.is_of_kind(&term("explicitUniv")) {
        type_head_ident(t.get_arg(0))
    } else if t.is_of_kind(&term("paren")) || t.is_of_kind(&term("explicit")) {
        type_head_ident(t.get_arg(1))
    } else {
        None
    }
}

/// [`parentless_structure`], with a non-empty `extends` slot allowed when `parents` holds.
fn structure_conditionals(stx: &Syntax, parents: bool) -> Option<ParentlessStructure> {
    let k = decl_kinds();
    if !stx.is_of_kind(&k.declaration) {
        return None;
    }
    let d = stx.get_arg(1);
    if !d.is_of_kind(&k.structure) || (!parents && !d.get_arg(3).is_none()) {
        return None;
    }
    let mut stack = vec![d.get_arg(4)];
    while let Some(t) = stack.pop() {
        if t.is_of_kind(&k.struct_fields) {
            let known = t
                .get_arg(0)
                .get_args()
                .iter()
                .all(|f| k.field_binders.iter().any(|b| f.is_of_kind(b)));
            if !known {
                return None;
            }
        } else {
            stack.extend(t.get_args().iter());
        }
    }
    let mut ext = false;
    let mut attrs = vec![stx.get_arg(0).get_arg(1)];
    while let Some(t) = attrs.pop() {
        if t.is_of_kind(&Name::dotted("Lean.Parser.Term.attrInstance")) {
            // The attribute's name: the identifier of `Attr.simple`, else the first atom or
            // identifier of its syntax (`@[ext]` is `Lean.Elab.Tactic.Ext.ext`, atom `ext`).
            // A name the port cannot read counts as `ext` (the wide side).
            let mut name = None;
            let mut first = vec![t.get_arg(1)];
            while let Some(a) = first.pop() {
                if a.is_atom() {
                    name = Some(a.get_atom_val().trim().to_string());
                    break;
                }
                if a.is_ident() {
                    name = a
                        .get_id()
                        .erase_macro_scopes()
                        .last_str()
                        .map(str::to_string);
                    break;
                }
                first.extend(a.get_args().iter().rev());
            }
            ext |= name.as_deref().is_none_or(|n| n == "ext");
        } else {
            attrs.extend(t.get_args().iter());
        }
    }
    let mut deriving = false;
    let mut nodes = vec![d.get_arg(5)];
    while let Some(t) = nodes.pop() {
        deriving |= t.is_atom() && t.get_atom_val().trim() == "deriving";
        nodes.extend(t.get_args().iter());
    }
    Some(ParentlessStructure { ext, deriving })
}

/// The identifier of a `declId` position as `expandDeclIdCore` reads it
/// (`Lean/Elab/DeclModifiers.lean:298-304`): an identifier in the place of the node is the name
/// itself (a macro's expansion puts one there), else the node's first child.
pub(crate) fn decl_id_ident(d: &Syntax) -> &Syntax {
    if d.is_ident() {
        d
    } else {
        d.get_arg(0)
    }
}

fn decl_id_name(d: &Syntax) -> Option<Name> {
    let id = decl_id_ident(d);
    id.is_ident().then(|| id.get_id().clone())
}

/// The names a command declares, as written (`collectDecls` of the gold tool: declarations,
/// Mathlib's `lemma`, `class abbrev`, Batteries' `alias` and `alias ⟨a, b⟩`; `mutual` and `in`
/// are handled by the tracker, which elaborates their parts).
pub fn declared_names(stx: &Syntax) -> Vec<DeclaredName> {
    let k = decl_kinds();
    let Syntax::Node(node) = stx else {
        return Vec::new();
    };
    // `declModifiers` is the first child of every declaration command: docComment?,
    // attributes?, visibility?, protected?, computeKind?, unsafe?, (partial | nonrec)?.
    let (visibility, protected) = modifier_flags(stx.get_arg(0));
    let one = |name: Name, structure_like, namespaced| DeclaredName {
        name,
        structure_like,
        namespaced,
        private: visibility == Visibility::Private,
        public: visibility == Visibility::Public,
        protected,
        members: Vec::new(),
    };
    let named = |n: Option<Name>, structure_like, namespaced| {
        n.map(|name| one(name, structure_like, namespaced))
            .into_iter()
            .collect::<Vec<_>>()
    };
    let kind = &node.kind;
    if *kind == k.declaration {
        let d = stx.get_arg(1);
        let dk = d.get_kind();
        if dk == k.abbrev
            || dk == k.definition
            || dk == k.theorem
            || dk == k.opaque
            || dk == k.axiom
        {
            named(decl_id_name(d.get_arg(1)), StructureLike::No, true)
        } else if dk == k.instance {
            match d.get_arg(3).get_args().first() {
                Some(id) => named(decl_id_name(id), StructureLike::No, true),
                None => vec![one(Name::anonymous(), StructureLike::No, false)],
            }
        } else if dk == k.inductive || dk == k.class_inductive || dk == k.structure {
            let mut out = named(decl_id_name(d.get_arg(1)), StructureLike::Type, true);
            for n in &mut out {
                n.members = members(d, dk == k.structure);
            }
            out
        } else if dk == k.coinductive {
            // Not `isNamedDecl`: no `expandNamespacedDeclaration`.
            let mut out = named(decl_id_name(d.get_arg(1)), StructureLike::Type, false);
            for n in &mut out {
                n.members = members(d, false);
            }
            out
        } else {
            Vec::new()
        }
    } else if *kind == k.lemma {
        // Mathlib's `lemma` expands to `theorem`.
        named(
            decl_id_name(stx.get_arg(1).get_arg(1)),
            StructureLike::No,
            true,
        )
    } else if *kind == k.class_abbrev {
        // Mathlib's `class abbrev` expands to a `class` (a structure declaration).
        named(
            decl_id_name(stx.get_arg(3)),
            StructureLike::ClassAbbrev,
            true,
        )
    } else if *kind == k.alias {
        // Batteries' `alias` adds its declaration itself (`mkDeclName`, `addDecl`).
        named(decl_id_name(stx.get_arg(2)), StructureLike::No, false)
    } else if *kind == k.initialize {
        // `elabInitialize` (`Lean/Elab/Declaration.lean`, lines 360-379): with `id : type ←` it
        // elaborates `opaque $id : $type` (a named declaration, `expandNamespacedDeclaration`)
        // under the command's visibility, besides a private `initFn` with the macro scope of
        // the quotation; without, only that private `initFn`.
        let named_id = stx
            .get_arg(2)
            .get_args()
            .first()
            .filter(|id| id.is_ident())
            .map(|id| id.get_id().clone());
        named(named_id, StructureLike::No, true)
    } else if *kind == k.alias_lr {
        // `alias ⟨a, b⟩ := c`: the two `binderIdent`s; `_` declares nothing.
        [stx.get_arg(3), stx.get_arg(5)]
            .into_iter()
            .filter_map(|b| {
                let id = if b.is_ident() { b } else { b.get_arg(0) };
                id.is_ident()
                    .then(|| one(id.get_id().clone(), StructureLike::No, false))
            })
            .collect()
    } else {
        Vec::new()
    }
}

/// Whether `stx`, of the commands of [`declared_names`], adds its constant as a definition
/// (`addPreDefinitions`, `Lean/Elab/PreDefinition/Main.lean:285`): `def`, `abbrev`, `instance`,
/// `opaque`, `theorem`, Mathlib's `lemma`, the `opaque` of an `initialize`. Not an axiom, an
/// inductive type, a structure, nor Batteries' `alias`, which adds it itself.
pub(super) fn adds_a_definition(stx: &Syntax) -> bool {
    let k = decl_kinds();
    let kind = stx.get_kind();
    if kind != k.declaration {
        return kind == k.lemma || kind == k.initialize;
    }
    let kind = stx.get_arg(1).get_kind();
    kind == k.definition
        || kind == k.abbrev
        || kind == k.instance
        || kind == k.opaque
        || kind == k.theorem
}

/// For a syntax-defining command (`notation`, mixfix, `syntax`, `macro`, `elab`,
/// `binder_predicate`, `notation3`), the namespaces the declarations it adds register: they are
/// named `curr ++ n`, with `n` the `(name := n)` given or a generated one-component name, so
/// `registerNamePrefixes` registers the current namespace, its prefixes, and the prefixes inside
/// `n`.
pub fn syntax_declaration_prefixes(stx: &Syntax, curr: &Name, out: &mut dyn FnMut(&Name)) {
    syntax_prefixes_with(stx, curr, false, out);
}

/// [`syntax_declaration_prefixes`]; `keep_root` is the planted fault `SyntaxRootKept`.
pub(super) fn syntax_prefixes_with(
    stx: &Syntax,
    curr: &Name,
    keep_root: bool,
    out: &mut dyn FnMut(&Name),
) {
    let k = decl_kinds();
    let Syntax::Node(node) = stx else { return };
    if !k.syntax_defining.contains(&node.kind) {
        return;
    }
    let name = match syntax_declared_constant(stx, curr, keep_root) {
        Some((n, _)) => n,
        None => Name::mk_str(curr, "stx"),
    };
    name_prefixes(&name, out);
    // The command elaborates `def n`, so `expandNamespacedDeclaration` opens the namespaces of a
    // name `n` not under `_root_`, also where `registerNamePrefixes` registers none (`Bar._b`;
    // step S4v, eighth run, finding R2b-F6; real Lean: `pl_gen_syntaxunder`).
    if let Some((pre, _)) = syntax_written_name(stx).and_then(|(n, _)| declared_namespace(&n)) {
        scope_names(curr, &pre, out);
    }
}

/// The parser constant a syntax-defining command declares when the tree names it, and whether
/// it is private (`Lean/Elab/Syntax.lean`): `syntax n := …` (`elabSyntaxAbbrev`: `def n`, private
/// with a `private` visibility) and every syntax-defining command with `(name := n)`
/// (`elabSyntax`: `def n`, private for a `local` attribute kind; `notation`, `macro`, `elab`
/// and the others expand to it), both `curr ++ n`. A generated name (`mkNameFromParserSyntax`)
/// gives `None`. The visibility is the one of the generated `meta def`: the abbreviation's
/// written one (`elabSyntaxAbbrev`, line 489: none inherits the scope's), and
/// `visibility.ofAttrKind` for `(name := n)` (`Lean/Elab/Command.lean`, lines 1211-1212:
/// `private` for `local`, `public` otherwise, whatever the scope). A name written under
/// `_root_` is the full name without it (`mkDeclName`, `Lean/Elab/DeclModifiers.lean`; step S4v,
/// eighth run, finding R2b-F2; real Lean: `pl_gen_rootname`, `pl_gen_rootabbr`).
/// `keep_root` is the planted fault `SyntaxRootKept`.
pub(super) fn syntax_declared_constant(
    stx: &Syntax,
    curr: &Name,
    keep_root: bool,
) -> Option<(Name, Visibility)> {
    let root = Name::mk_simple("_root_");
    let full = |n: &Name| {
        if !keep_root && root.is_prefix_of(n) {
            n.replace_prefix(&root, &Name::anonymous())
        } else {
            curr.append(n)
        }
    };
    syntax_written_name(stx).map(|(n, visibility)| (full(&n), visibility))
}

/// The name a syntax-defining command writes, as written, with the visibility of its constant;
/// `None` for a name below `_root_` that the `def` of the command is refused for
/// ([`refused_root_name`]; real Lean: `p11_root_forms`, `p11_root_more`).
pub(super) fn syntax_written_name(stx: &Syntax) -> Option<(Name, Visibility)> {
    let k = decl_kinds();
    let Syntax::Node(node) = stx else {
        return None;
    };
    if node.kind == k.syntax_abbrev {
        // optional docComment, optional visibility, "syntax", ident, ":=", many1 stx
        let id = stx.get_arg(3);
        let visibility = Visibility::of_optional(stx.get_arg(1));
        let stands = id.is_ident() && refused_root_name(id.get_id()).is_none();
        return stands.then(|| (id.get_id().clone(), visibility));
    }
    if !k.syntax_defining.contains(&node.kind) {
        return None;
    }
    // `(name := n)` is optional: a direct child, or the child of an optional's null node.
    let given = node
        .args
        .iter()
        .flat_map(|a| std::iter::once(a).chain(a.get_args().first()))
        .find(|a| a.is_of_kind(&k.named_name))
        .map(|n| n.get_arg(3))
        .filter(|id| id.is_ident() && refused_root_name(id.get_id()).is_none())
        .map(|id| id.get_id().clone())?;
    let local = node.args.iter().any(|a| {
        a.is_of_kind(&k.attr_kind)
            && a.get_arg(0)
                .get_args()
                .first()
                .is_some_and(|x| x.is_of_kind(&k.local))
    });
    let visibility = if local {
        Visibility::Private
    } else {
        Visibility::Public
    };
    Some((given, visibility))
}

/// `getDeclName?` (`Lean/Elab/Declaration.lean`, lines 58-70): the declaration identifier of a
/// named declaration (`isNamedDecl`, lines 38-50) or of an `instance` with a name
/// (`isInstanceDecl`, lines 53-55; `optDeclId` is argument 3), as the path of its node.
fn decl_id_of(stx: &Syntax) -> Option<(usize, Option<usize>)> {
    let k = decl_kinds();
    if !stx.is_of_kind(&k.declaration) {
        return None;
    }
    let decl = stx.get_arg(1);
    let dk = decl.get_kind();
    let named = [
        &k.abbrev,
        &k.definition,
        &k.theorem,
        &k.opaque,
        &k.axiom,
        &k.inductive,
        &k.class_inductive,
        &k.structure,
    ];
    if named.contains(&&dk) {
        Some((1, None))
    } else if dk == k.instance {
        (!decl.get_arg(3).is_none()).then_some((3, Some(0)))
    } else {
        None
    }
}

/// `expandDeclIdCore` (`Lean/Elab/DeclModifiers.lean`): the name of a `declId` (or of an
/// identifier).
fn decl_id_core(decl_id: &Syntax) -> Name {
    if decl_id.is_ident() {
        decl_id.get_id().clone()
    } else {
        decl_id.get_arg(0).get_id().clone()
    }
}

/// `expandDeclNamespace?` (`Lean/Elab/Declaration.lean`, lines 86-100) for the expansion of
/// `expandNamespacedDeclaration` (lines 150-158): a declaration named `Foo.Bla.f` gives
/// `(Foo.Bla, the declaration named f)` (macro scopes kept: `extractMacroScopes`, then
/// `review` with the short name; `setDeclIdName`, lines 27-35, keeps the head information of
/// the `declId`); a name with `_root_` as prefix, an atomic name and a nameless instance give
/// `None` (the error Lean throws for some `_root_` names is [`refused_root_name`]).
pub fn expand_decl_namespace(stx: &Syntax) -> Option<(Name, Syntax)> {
    let (pre, short) = declared_namespace(&declaration_name(stx)?)?;
    Some((pre, set_declaration_name(stx, short)?))
}

/// The namespace a declared name opens and the name left in it (`expandDeclNamespace?`,
/// `Lean/Elab/Declaration.lean`, lines 90-99, on the name alone): `Foo.Bla.f` gives `Foo.Bla`
/// and `f`, with the macro scopes on the short name; `None` below `_root_`, for an atomic name
/// and for one whose last component is a number.
pub(crate) fn declared_namespace(name: &Name) -> Option<(Name, Name)> {
    if Name::mk_simple("_root_").is_prefix_of(name) {
        return None;
    }
    let mut view = name.extract_macro_scopes();
    let NameView::Str(pre, short) = view.name.view() else {
        return None;
    };
    if pre.is_anonymous() {
        return None;
    }
    let pre = pre.clone();
    view.name = Name::mk_simple(short);
    Some((pre, view.review()))
}

/// The error of `ensureValidNamespace` (`Lean/Elab/Declaration.lean`, lines 18-25) that
/// `expandDeclNamespace?` (lines 90-94) throws for a declared name below `_root_`: the rest of
/// the name, read from its last component on, has a number (every name with macro scopes ends in
/// numbers) or `_root_` once more. Real Lean: `c2_root_scoped2`; more forms: `p11_root_forms`.
pub(crate) fn refused_root_name(name: &Name) -> Option<ElabIssue> {
    let root = Name::mk_simple("_root_");
    if !root.is_prefix_of(name) {
        return None;
    }
    let mut rest = name.replace_prefix(&root, &Name::anonymous());
    loop {
        let reserved = match rest.view() {
            NameView::Anonymous => return None,
            NameView::Str(_, s) if s != "_root_" => {
                rest = rest.get_prefix();
                continue;
            }
            NameView::Str(..) => true,
            NameView::Num(..) => false,
        };
        return Some(ElabIssue::InvalidNamespace {
            name: rest,
            reserved,
        });
    }
}

/// The kind of `initialize` and `builtin_initialize`.
pub(super) fn initialize_kind() -> &'static Name {
    &decl_kinds().initialize
}

/// [`refused_root_name`] of the declaration `stx` (`getDeclName?`: `None` for a nameless one and
/// for another command).
pub(super) fn refused_declaration_name(stx: &Syntax) -> Option<ElabIssue> {
    refused_root_name(&declaration_name(stx)?)
}

/// `getDeclName?` (`Lean/Elab/Declaration.lean:73-84`): the name of the declaration as written.
fn declaration_name(stx: &Syntax) -> Option<Name> {
    let (arg, inner) = decl_id_of(stx)?;
    let holder = stx.get_arg(1).get_arg(arg);
    Some(decl_id_core(match inner {
        Some(i) => holder.get_arg(i),
        None => holder,
    }))
}

/// `setDeclName` with `setDeclIdName` (`Lean/Elab/Declaration.lean:27-71`): the declaration with
/// another name, the head information of the `declId` kept.
fn set_declaration_name(stx: &Syntax, name: Name) -> Option<Syntax> {
    let (arg, inner) = decl_id_of(stx)?;
    let decl = stx.get_arg(1);
    let holder = decl.get_arg(arg);
    let decl_id = match inner {
        Some(i) => holder.get_arg(i),
        None => holder,
    };
    let id = Syntax::mk_ident(name).set_info(decl_id.get_head_info());
    let new_decl_id = if decl_id.is_ident() {
        id
    } else {
        decl_id.set_arg(0, id)
    };
    let new_holder = match inner {
        Some(i) => holder.set_arg(i, new_decl_id),
        None => new_decl_id,
    };
    Some(stx.set_arg(1, decl.set_arg(arg, new_holder)))
}

/// The renaming of `expandMutualNamespace` (`Lean/Elab/Declaration.lean:245-248`): the
/// declaration without the prefix `common` of its name (macro scopes kept).
pub(super) fn without_decl_prefix(stx: &Syntax, common: &Name) -> Option<Syntax> {
    let mut view = declaration_name(stx)?.extract_macro_scopes();
    view.name = view.name.replace_prefix(common, &Name::anonymous());
    set_declaration_name(stx, view.review())
}

/// Whether `elabMutual` elaborates a block of the elements (`Lean/Elab/Declaration.lean:105-108,
/// 187-190, 279-289`): every one a definition (`isDefLike`, an `axiom` is none), or every one an
/// inductive type or a structure; any other block is refused ("invalid mutual block").
pub(super) fn mutual_elements_agree(elems: &[Syntax]) -> bool {
    let k = decl_kinds();
    let all = |kinds: &[&Name]| {
        elems
            .iter()
            .all(|e| e.is_of_kind(&k.declaration) && kinds.contains(&&e.get_arg(1).get_kind()))
    };
    let example = Name::dotted("Lean.Parser.Command.example");
    all(&[
        &k.abbrev,
        &k.definition,
        &k.theorem,
        &k.opaque,
        &k.instance,
        &example,
    ]) || all(&[
        &k.inductive,
        &k.coinductive,
        &k.class_inductive,
        &k.structure,
    ])
}

/// The `declId` of a declaration and the parts of it whose levels are the declaration's:
/// everything behind the name.
pub(super) struct Leveled<'s> {
    pub(super) decl_id: &'s Syntax,
    pub(super) parts: &'s [Syntax],
}

/// [`Leveled`] of a declaration command, Mathlib's `lemma` and `class abbrev`; `None` for a
/// declaration without a `declId` and for every other command.
pub(super) fn leveled(stx: &Syntax) -> Option<Leveled<'_>> {
    let k = decl_kinds();
    let kind = stx.get_kind();
    let (holder, at) = if kind == k.declaration {
        let decl = stx.get_arg(1);
        (decl, if decl.is_of_kind(&k.instance) { 3 } else { 1 })
    } else if kind == k.lemma {
        (stx.get_arg(1), 1)
    } else if kind == k.class_abbrev {
        (stx, 3)
    } else {
        return None;
    };
    // `instance` holds its name in an optional node.
    let given = holder.get_arg(at);
    let decl_id = if holder.is_of_kind(&k.instance) {
        given.get_args().first()?
    } else {
        given
    };
    let parts = holder.get_args().get(at + 1..)?;
    Some(Leveled { decl_id, parts })
}

/// The universe names written behind the name of a `declId` (`expandDeclIdCore`,
/// `Lean/Elab/DeclModifiers.lean:298-304`): the identifier, then `(".{" ident,+ "}")?`; an
/// identifier in the node's place has none.
pub(super) fn level_names(decl_id: &Syntax) -> Vec<Name> {
    if decl_id.is_ident() {
        return Vec::new();
    }
    let names = decl_id.get_arg(1).get_arg(1).get_args();
    names
        .iter()
        .step_by(2)
        .map(|u| u.get_id().clone())
        .collect()
}

/// **The headers of a block of definitions that Lean refuses** (step S4w, part 3f, rule R-3f-2,
/// entry S4w-50): `check` with `checkModifiers` and `checkKinds`
/// (`Lean/Elab/MutualDef.lean:75-113`), called for every header in `elabHeaders` (`:290`),
/// behind the name check of every element (`:1207-1211`). The words of Lean's message for the
/// first condition the TEXT decides; `None` where it decides none, and for a block that is not
/// one of definitions.
///
/// What Lean compares is read from the element's own text. `unsafe`, `noncomputable` / `meta`
/// and `partial` are the tokens of its `declModifiers` (`elabModifiers`,
/// `Lean/Elab/DeclModifiers.lean:205-229`): a `noncomputable section` is not read into them,
/// and `mkDefView` (`Lean/Elab/DefView.lean:221-224`) turns only a regular definition of a
/// `meta section` into `meta`, never a theorem. The kind is the element's keyword. The
/// universe names are those written behind the name (`expandDeclId`). Lean compares the names
/// AFTER auto-binding (`:257`, `:279`), which is not read here (entry S4w-53): with
/// `autoImplicit` on, Lean's default, a universe auto-bound in ONE header is refused by Lean
/// and known here (real Lean: the inputs `b4_autobound_universe` and `b4c_autobound_default`
/// of the re-check of part 3f), and a valid block whose lists differ as written and are made
/// equal by auto-binding pays the gap (`b4a_autobound_cost` there).
/// Each element is compared with the FIRST (`:103-108`).
pub(super) fn mutual_headers_refused(elems: &[Syntax]) -> Option<&'static str> {
    struct Header {
        is_unsafe: bool,
        noncomputable: bool,
        meta: bool,
        partial: bool,
        example: bool,
        theorem: bool,
        levels: Vec<Name>,
    }
    let k = decl_kinds();
    let example = Name::dotted("Lean.Parser.Command.example");
    let meta = Name::dotted("Lean.Parser.Command.meta");
    let partial = Name::dotted("Lean.Parser.Command.partial");
    let header = |e: &Syntax| -> Option<Header> {
        if !e.is_of_kind(&k.declaration) {
            return None;
        }
        let dk = e.get_arg(1).get_kind();
        let definitions = [
            &k.abbrev,
            &k.definition,
            &k.theorem,
            &k.opaque,
            &k.instance,
            &example,
        ];
        if !definitions.contains(&&dk) {
            return None;
        }
        // `declModifiers`: docComment?, attributes?, visibility?, protected?, computeKind?,
        // unsafe?, (partial | nonrec)?.
        let modifiers = e.get_arg(0);
        let compute = modifiers.get_arg(4);
        let has_compute = !compute.get_args().is_empty();
        let is_meta = has_compute && compute.get_arg(0).is_of_kind(&meta);
        let levels = decl_id_of(e)
            .map(|(arg, inner)| {
                let holder = e.get_arg(1).get_arg(arg);
                let decl_id = match inner {
                    Some(i) => holder.get_arg(i),
                    None => holder,
                };
                level_names(decl_id)
            })
            .unwrap_or_default();
        Some(Header {
            is_unsafe: !modifiers.get_arg(5).get_args().is_empty(),
            noncomputable: has_compute && !is_meta,
            meta: is_meta,
            partial: modifiers.get_arg(6).get_arg(0).is_of_kind(&partial),
            example: dk == example,
            theorem: dk == k.theorem,
            levels,
        })
    };
    let headers = elems.iter().map(header).collect::<Option<Vec<_>>>()?;
    let first = headers.first()?;
    for (i, h) in headers.iter().enumerate() {
        // `check`, the conditions of one header (`:90-101`).
        if h.theorem && h.is_unsafe {
            return Some("'unsafe' theorems are not allowed");
        }
        if h.theorem && h.partial {
            return Some("'partial' theorems are not allowed");
        }
        if h.theorem && h.meta {
            return Some("'meta' theorems are not allowed");
        }
        if h.theorem && h.noncomputable {
            return Some("'theorem' subsumes 'noncomputable'");
        }
        if h.noncomputable && h.partial {
            return Some("'noncomputable partial' is not allowed");
        }
        if h.partial && h.is_unsafe {
            return Some("'unsafe' subsumes 'partial'");
        }
        if i == 0 {
            continue;
        }
        // Against the first header (`:103-108`): the universe names, `checkModifiers`,
        // `checkKinds`.
        if h.levels != first.levels {
            return Some("universe parameters mismatch");
        }
        if h.is_unsafe != first.is_unsafe {
            return Some("cannot mix unsafe and safe definitions");
        }
        if h.noncomputable != first.noncomputable {
            return Some("cannot mix computable and non-computable definitions");
        }
        if h.partial != first.partial {
            return Some("cannot mix partial and non-partial definitions");
        }
        if h.example != first.example {
            return Some("cannot mix examples and definitions");
        }
        if h.theorem != first.theorem {
            return Some("cannot mix theorems and definitions");
        }
    }
    None
}

/// **`nonrec` in a block of two or more definitions** (step S4w, part 3g, rule R-3g-1): Lean
/// refuses the block in the loop that makes the views of its elements, before the name of any
/// element is checked (`if ds.size > 1 && modifiers.isNonrec`,
/// `Lean/Elab/MutualDef.lean:1535-1536`; real Lean: `r3g_mix_nonrec`, `r3g_nonrec_certain`).
/// Whether the elements are two or more definitions and one of them has `nonrec` among its
/// `declModifiers`. A block of ONE element is not refused there (real Lean:
/// `r3g_ctl_nonrec_one`).
pub(super) fn mutual_nonrec_refused(elems: &[Syntax]) -> bool {
    let k = decl_kinds();
    let example = Name::dotted("Lean.Parser.Command.example");
    let nonrec = Name::dotted("Lean.Parser.Command.nonrec");
    let definitions = [
        &k.abbrev,
        &k.definition,
        &k.theorem,
        &k.opaque,
        &k.instance,
        &example,
    ];
    // `declModifiers`: position 6 is `(partial | nonrec)?`.
    elems.len() > 1
        && elems.iter().all(|e| {
            e.is_of_kind(&k.declaration) && definitions.contains(&&e.get_arg(1).get_kind())
        })
        && elems
            .iter()
            .any(|e| e.get_arg(0).get_arg(6).get_arg(0).is_of_kind(&nonrec))
}

/// Whether one of the `macro_rules` of `scoped[NS] cmd` accepts the command. The rules of the
/// pinned Mathlib (and none of its packages has one) are those of `Mathlib/Tactic/ScopedNS.lean`
/// (`notation`, the five mixfix forms, `attribute`) and of `Mathlib/Util/Notation3.lean`
/// (`notation3`): `notation`, a mixfix command or `notation3` without documentation, attributes
/// or attribute kind of its own, or `attribute` when `scoped[NS]` has no documentation comment
/// and no attributes.
pub(super) fn scoped_ns_accepts(stx: &Syntax, cmd: &Syntax) -> bool {
    let k = decl_kinds();
    let kind = cmd.get_kind();
    if kind == k.notation || kind == k.mixfix || kind == k.notation3 {
        // `$[$doc]? $(attr)? scoped[$ns] notation …`: the inner command has no documentation,
        // attributes or attribute kind of its own (the same three first children for the three
        // commands: docComment?, attributes?, attrKind).
        cmd.get_arg(0).is_none() && cmd.get_arg(1).is_none() && cmd.get_arg(2).get_arg(0).is_none()
    } else if kind == k.attribute {
        stx.get_arg(0).is_none() && stx.get_arg(1).is_none()
    } else {
        false
    }
}
