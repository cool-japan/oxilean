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
        let root = Name::mk_simple("_root_");
        if d.namespaced && !root.is_prefix_of(&d.name) {
            // `expandNamespacedDeclaration`: `namespace pre … end pre` around the declaration.
            if let NameView::Str(pre, _) = d.name.view() {
                if !pre.is_anonymous() {
                    scope_names(curr, pre, out);
                }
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
    named_name: Name,
    syntax_abbrev: Name,
    attr_kind: Name,
    local: Name,
    syntax_defining: Vec<Name>,
    notation: Name,
    mixfix: Name,
    attribute: Name,
    private: Name,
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
/// `private` and `protected` of a `declModifiers` node.
fn modifier_flags(modifiers: &Syntax) -> (bool, bool) {
    let private = modifiers
        .get_arg(2)
        .get_args()
        .first()
        .is_some_and(|v| v.is_of_kind(&decl_kinds().private));
    (private, !modifiers.get_arg(3).get_args().is_empty())
}

/// The members of a type declaration `d` (`inductive`, `class inductive`, `coinductive`,
/// `structure`, `class`): its constructors and fields as the tree names them. Only the
/// declaration's own children, their lists and `structFields` are searched (terms are not).
fn members(d: &Syntax, structure: bool) -> Vec<Member> {
    let k = decl_kinds();
    let mut out = Vec::new();
    let mut ctor_given = false;
    fn walk(stx: &Syntax, k: &DeclKinds, out: &mut Vec<Member>, ctor_given: &mut bool) {
        let Syntax::Node(node) = stx else { return };
        let member = |id: &Syntax, modifiers: &Syntax| {
            let (private, protected) = modifier_flags(modifiers);
            id.is_ident().then(|| Member {
                name: id.get_id().clone(),
                private,
                protected,
            })
        };
        if node.kind == k.ctor {
            out.extend(member(stx.get_arg(3), stx.get_arg(2)));
        } else if node.kind == k.struct_ctor {
            *ctor_given = true;
            out.extend(member(stx.get_arg(1), stx.get_arg(0)));
        } else if node.kind == k.field_binders[0] {
            out.extend(member(stx.get_arg(1), stx.get_arg(0)));
        } else if k.field_binders[1..].contains(&node.kind) {
            for id in stx.get_arg(2).get_args() {
                out.extend(member(id, stx.get_arg(0)));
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

fn decl_id_name(d: &Syntax) -> Option<Name> {
    let id = if d.is_ident() { d } else { d.get_arg(0) };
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
    let (private, protected) = modifier_flags(stx.get_arg(0));
    let one = |name: Name, structure_like, namespaced| DeclaredName {
        name,
        structure_like,
        namespaced,
        private,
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

/// For a syntax-defining command (`notation`, mixfix, `syntax`, `macro`, `elab`,
/// `binder_predicate`, `notation3`), the namespaces the declarations it adds register: they are
/// named `curr ++ n`, with `n` the `(name := n)` given or a generated one-component name, so
/// `registerNamePrefixes` registers the current namespace, its prefixes, and the prefixes inside
/// `n`.
pub fn syntax_declaration_prefixes(stx: &Syntax, curr: &Name, out: &mut dyn FnMut(&Name)) {
    let k = decl_kinds();
    let Syntax::Node(node) = stx else { return };
    if !k.syntax_defining.contains(&node.kind) {
        return;
    }
    let name = match syntax_declared_constant(stx, curr) {
        Some((n, _)) => n,
        None => Name::mk_str(curr, "stx"),
    };
    name_prefixes(&name, out);
}

/// The parser constant a syntax-defining command declares when the tree names it, and whether
/// it is private (`Lean/Elab/Syntax.lean`): `syntax n := …` (`elabSyntaxAbbrev`: `def n`, private
/// with a `private` visibility) and every syntax-defining command with `(name := n)`
/// (`elabSyntax`: `def n`, private for a `local` attribute kind; `notation`, `macro`, `elab`
/// and the others expand to it), both `curr ++ n`. A generated name (`mkNameFromParserSyntax`)
/// gives `None`.
pub fn syntax_declared_constant(stx: &Syntax, curr: &Name) -> Option<(Name, bool)> {
    let k = decl_kinds();
    let Syntax::Node(node) = stx else {
        return None;
    };
    if node.kind == k.syntax_abbrev {
        // optional docComment, optional visibility, "syntax", ident, ":=", many1 stx
        let id = stx.get_arg(3);
        let private = stx
            .get_arg(1)
            .get_args()
            .first()
            .is_some_and(|v| v.is_of_kind(&k.private));
        return id.is_ident().then(|| (curr.append(id.get_id()), private));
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
        .filter(|id| id.is_ident())
        .map(|id| id.get_id().clone())?;
    let local = node.args.iter().any(|a| {
        a.is_of_kind(&k.attr_kind)
            && a.get_arg(0)
                .get_args()
                .first()
                .is_some_and(|x| x.is_of_kind(&k.local))
    });
    Some((curr.append(&given), local))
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
