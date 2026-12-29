//! **Namespaces and parser-typed constants** of an environment, and Lean's global name
//! resolution over them.
//!
//! * [`NamespaceSet`]: `env.isNamespace`. The namespaces of the imported modules whose data is
//!   loaded ([`crate::module::ImportedModule::has_data`]: a `module` file sees its direct
//!   imports and, behind them, public imports only), plus what the file registers.
//! * [`ConstTable`]: the parser-typed constants (`Parser`, `TrailingParser`, `ParserDescr`,
//!   `TrailingParserDescr`) with their module.
//! * [`resolve_global_name`]: a port of `Lean.ResolveName.resolveGlobalName`.

use super::shared::{ByHash, SharedSet};
use super::ParserConstInfo;
use crate::name::{MacroScopesView, Name, NameComponent, NameView};
use crate::parser::OpenDecl;
use std::collections::{HashMap, HashSet};
use std::ops::ControlFlow;
use std::sync::Arc;

/// The namespaces each imported module registers (`namespacesExt`'s exported entries per
/// module), indexed by name: the environment-wide part of `isNamespace`, built once and shared
/// by every file of an environment.
///
/// A module's entries are its own registrations only. Lean does not close them under prefixes
/// (`registerNamespace` adds one name; a prefix is a namespace because some loaded module, or
/// the file, registered it too), and neither does this index.
#[derive(Clone, Debug, Default)]
pub struct ModuleNamespaces {
    modules: Vec<Name>,
    module_ids: HashMap<Name, u32>,
    by_name: HashMap<Name, Vec<u32>>,
}

impl ModuleNamespaces {
    /// The empty index.
    pub fn new() -> ModuleNamespaces {
        ModuleNamespaces::default()
    }

    /// The identifier of `module`, added if it is new.
    fn intern(&mut self, module: &Name) -> u32 {
        if let Some(id) = self.module_ids.get(module) {
            return *id;
        }
        let id = u32::try_from(self.modules.len()).unwrap_or(u32::MAX);
        self.modules.push(module.clone());
        self.module_ids.insert(module.clone(), id);
        id
    }

    /// Records that `module` registers the namespaces `names`.
    pub fn add(&mut self, module: &Name, names: impl IntoIterator<Item = Name>) {
        let id = self.intern(module);
        for name in names {
            let list = self.by_name.entry(name).or_default();
            if !list.contains(&id) {
                list.push(id);
            }
        }
    }

    /// The modules known to the index (in the order they were first added).
    pub fn modules(&self) -> &[Name] {
        &self.modules
    }

    /// The identifier of a module of the index.
    pub fn module_id(&self, module: &Name) -> Option<u32> {
        self.module_ids.get(module).copied()
    }

    /// The modules that register `ns`.
    pub fn registered_by(&self, ns: &Name) -> impl Iterator<Item = &Name> {
        self.by_name
            .get(ns)
            .map(Vec::as_slice)
            .unwrap_or_default()
            .iter()
            .filter_map(|id| self.modules.get(*id as usize))
    }

    /// For every module of the index, whether its data is loaded according to `loaded`
    /// (indexed by module identifier; the argument of [`NamespaceSet::from_modules`]).
    pub fn loaded_mask(&self, loaded: &dyn Fn(&Name) -> bool) -> Arc<[bool]> {
        self.modules.iter().map(loaded).collect()
    }

    /// The number of distinct namespaces.
    pub fn len(&self) -> usize {
        self.by_name.len()
    }

    /// `true` when no namespace is recorded.
    pub fn is_empty(&self) -> bool {
        self.by_name.is_empty()
    }

    fn contains_loaded(&self, ns: &Name, loaded: &[bool]) -> bool {
        self.by_name.get(ns).is_some_and(|ids| {
            ids.iter()
                .any(|id| loaded.get(*id as usize).copied().unwrap_or(false))
        })
    }
}

/// Where the imported part of a [`NamespaceSet`] comes from.
#[derive(Clone, Debug)]
enum Imported {
    /// A set given as such.
    Set(Arc<HashSet<Name>>),
    /// The registrations of the modules whose data is loaded (`addImportedFn` of
    /// `namespacesExt` runs over the modules of `env.header.modules` with data).
    Modules {
        index: Arc<ModuleNamespaces>,
        loaded: Arc<[bool]>,
    },
}

impl Default for Imported {
    fn default() -> Imported {
        Imported::Set(Arc::new(HashSet::new()))
    }
}

/// The registered namespaces (`Lean.namespacesExt`): imported ones, shared, and the file's own.
///
/// The file's own registrations are not scoped: they survive `end` and the `section … end` of
/// an `… in` expansion (`namespacesExt` is a persistent extension, not a scoped one).
#[derive(Clone, Debug, Default)]
pub struct NamespaceSet {
    imported: Imported,
    own: SharedSet<Name, ByHash>,
}

impl NamespaceSet {
    /// The set of the given imported namespaces.
    pub fn from_imported(imported: HashSet<Name>) -> NamespaceSet {
        NamespaceSet {
            imported: Imported::Set(Arc::new(imported)),
            own: SharedSet::default(),
        }
    }

    /// The same imported set, shared, with no namespace of the file.
    pub fn with_shared(imported: Arc<HashSet<Name>>) -> NamespaceSet {
        NamespaceSet {
            imported: Imported::Set(imported),
            own: SharedSet::default(),
        }
    }

    /// The namespaces registered by the modules of `index` whose entry in `loaded` is `true`
    /// ([`ModuleNamespaces::loaded_mask`]), with no namespace of the file. A namespace is
    /// imported when **some** loaded module registered it: a module whose data is not loaded
    /// (a non-public import of a dependency, rule of [`crate::module::import_modules`]) adds
    /// nothing.
    pub fn from_modules(index: Arc<ModuleNamespaces>, loaded: Arc<[bool]>) -> NamespaceSet {
        NamespaceSet {
            imported: Imported::Modules { index, loaded },
            own: SharedSet::default(),
        }
    }

    /// `registerNamespace`: adds `ns` and, recursively, its proper prefixes (Lean stops at the
    /// first prefix that is already a namespace; the result is the same set).
    ///
    /// Lean's `registerNamespace` adds the one name; its callers register the prefixes before
    /// (one scope per component in `addScopes`, every prefix in `registerNamePrefixes`). Use
    /// [`NamespaceSet::register_one`] for the one name.
    pub fn register(&mut self, ns: &Name) {
        let mut current = ns.clone();
        while let NameView::Str(prefix, _) | NameView::Num(prefix, _) = current.view() {
            let prefix = prefix.clone();
            if self.contains(&current) {
                break;
            }
            self.own.insert(current);
            current = prefix;
        }
    }

    /// `Environment.registerNamespace env ns`: adds `ns` only. Returns `true` when it was not a
    /// namespace before. The anonymous name is stored like any other: Lean registers it when a
    /// scope is opened at the root (`addScope` with the root namespace), and `open _root_`
    /// resolves to it.
    pub fn register_one(&mut self, ns: &Name) -> bool {
        if self.contains(ns) {
            return false;
        }
        self.own.insert(ns.clone())
    }

    /// `env.isNamespace ns`.
    pub fn contains(&self, ns: &Name) -> bool {
        self.own.contains(ns)
            || match &self.imported {
                Imported::Set(set) => set.contains(ns),
                Imported::Modules { index, loaded } => index.contains_loaded(ns, loaded),
            }
    }

    /// The registered namespaces whose name has macro scopes (step S4v, ninth run:
    /// `env::context::possible`; a file has them only from a macro).
    pub(crate) fn with_macro_scopes(&self) -> Vec<Name> {
        let mut out: Vec<Name> = match &self.imported {
            Imported::Set(set) => set
                .iter()
                .filter(|n| n.has_macro_scopes())
                .cloned()
                .collect(),
            Imported::Modules { index, loaded } => index
                .by_name
                .keys()
                .filter(|n| n.has_macro_scopes() && index.contains_loaded(n, loaded))
                .cloned()
                .collect(),
        };
        out.extend(self.own.iter().filter(|n| n.has_macro_scopes()).cloned());
        out
    }

    /// `true` when `ns` is a namespace because an imported module registered it.
    pub fn is_imported(&self, ns: &Name) -> bool {
        match &self.imported {
            Imported::Set(set) => set.contains(ns),
            Imported::Modules { index, loaded } => index.contains_loaded(ns, loaded),
        }
    }

    /// The loaded modules that registered `ns` (step S4v, seventh run: a namespace is
    /// certain only when a module of the toolchain registered it); `None` for a set given
    /// without its modules.
    pub(crate) fn imported_registrars(&self, ns: &Name) -> Option<Vec<Name>> {
        match &self.imported {
            Imported::Set(_) => None,
            Imported::Modules { index, loaded } => Some(
                index
                    .by_name
                    .get(ns)
                    .map(Vec::as_slice)
                    .unwrap_or_default()
                    .iter()
                    .filter(|id| loaded.get(**id as usize).copied().unwrap_or(false))
                    .filter_map(|id| index.modules.get(*id as usize).cloned())
                    .collect(),
            ),
        }
    }

    /// The number of namespaces the file registered itself (imported ones are not counted:
    /// with a module index they are not enumerated).
    pub fn own_len(&self) -> usize {
        self.own.len()
    }

    /// The namespaces the file registered itself (not imported).
    pub fn own(&self) -> impl Iterator<Item = &Name> {
        self.own.iter()
    }
}

/// The parser-typed constants of an environment.
#[derive(Clone, Debug, Default)]
pub struct ConstTable {
    consts: HashMap<Name, ParserConstInfo>,
}

impl ConstTable {
    /// The empty table.
    pub fn new() -> ConstTable {
        ConstTable::default()
    }

    /// Adds (or replaces) a constant.
    pub fn insert(&mut self, name: Name, info: ParserConstInfo) {
        self.consts.insert(name, info);
    }

    /// The constant `name`.
    pub fn get(&self, name: &Name) -> Option<&ParserConstInfo> {
        self.consts.get(name)
    }

    /// `true` when `name` is a parser-typed constant.
    pub fn contains(&self, name: &Name) -> bool {
        self.consts.contains_key(name)
    }

    /// Every constant, in no order.
    pub(crate) fn every_parser_constant(&self) -> impl Iterator<Item = (&Name, &ParserConstInfo)> {
        self.consts.iter()
    }

    /// The number of constants.
    pub fn len(&self) -> usize {
        self.consts.len()
    }

    /// `true` when the table is empty.
    pub fn is_empty(&self) -> bool {
        self.consts.is_empty()
    }
}

/// What [`resolve_global_name`] and `resolveId` need to know about the declarations of the
/// environment ([`super::decls`] implements it from data).
pub trait Declarations {
    /// `env.contains n`: the constant `n` exists.
    fn contains(&self, name: &Name) -> bool;
    /// `containsDeclOrReserved env n`: a declaration (or reserved name) `n` exists.
    fn contains_decl(&self, name: &Name) -> bool;
    /// `isProtected env n`.
    fn is_protected(&self, name: &Name) -> bool;
    /// `getAliases env a skipProtected`: the declarations `export` made available as `a`.
    fn aliases(&self, alias: &Name, skip_protected: bool) -> Vec<Name>;
    /// The declarations of [`Self::aliases`] (none skipped) one by one, in their order, until
    /// `visit` breaks; a declaration may come twice. A set whose aliases have more targets than
    /// can be listed (step S4w, `env::generated::TargetSet`) makes them as they are read.
    ///
    /// ```
    /// use oxilean_syntax::env::names::Declarations;
    /// use oxilean_syntax::name::Name;
    /// use std::ops::ControlFlow;
    ///
    /// struct Two;
    /// impl Declarations for Two {
    ///     fn contains(&self, _: &Name) -> bool { false }
    ///     fn contains_decl(&self, _: &Name) -> bool { false }
    ///     fn is_protected(&self, _: &Name) -> bool { false }
    ///     fn aliases(&self, _: &Name, _: bool) -> Vec<Name> {
    ///         vec![Name::dotted("A.x"), Name::dotted("B.x")]
    ///     }
    ///     fn private_candidates(&self, _: &Name) -> Vec<Name> { Vec::new() }
    /// }
    /// let mut first = None;
    /// let stopped = Two.each_alias(&Name::dotted("x"), &mut |n| {
    ///     first = Some(n);
    ///     ControlFlow::Break(())
    /// });
    /// assert!(stopped.is_break());
    /// assert_eq!(first, Some(Name::dotted("A.x")));
    /// ```
    fn each_alias(
        &self,
        alias: &Name,
        visit: &mut dyn FnMut(Name) -> ControlFlow<()>,
    ) -> ControlFlow<()> {
        self.aliases(alias, false).into_iter().try_for_each(visit)
    }
    /// `mkPrivateName env n` and the private names of the `import all` modules that
    /// `resolvePrivateName` tries, in Lean's order.
    fn private_candidates(&self, name: &Name) -> Vec<Name>;
    /// `getRevAliases env n`: the aliases `export` made for `n`. Lean folds the alias map
    /// (`SMap`), whose order the data does not keep: the aliases come sorted by their text. The
    /// default is none (an environment without `export` aliases).
    fn rev_aliases(&self, target: &Name) -> Vec<Name> {
        let _ = target;
        Vec::new()
    }
    /// Step S4t ([`super::generated`]): a site that concludes from the absence of `name` (or,
    /// at [`super::generated::AbsentSite::Namespace`], of the namespace) tells the environment,
    /// which records it when Lean may have generated the name. The default records nothing (an
    /// environment that is complete, as mode G's recorded one).
    fn note_absent(&self, name: &Name, site: super::generated::AbsentSite) {
        let _ = (name, site);
    }
    /// Step S4v, sixth and seventh run: the constant `name` is CERTAIN, Lean's environment
    /// holds it. In a set that may hold refused declarations that is true only for a constant
    /// of the toolchain's shipped data (written from Lean's own environment); a constant the
    /// port entered from text, of the file being read or of the summary of a module outside
    /// the toolchain, is held whether Lean accepted its declaration or refused it (the sixth
    /// run took every imported constant as certain "because the import succeeded": untrue
    /// for a module that compiles under `#guard_msgs`, finding B1-F1 of the check of that
    /// run; `FileDecls::is_certain`). The name of the method is the sixth run's. The
    /// default is the safe side: every constant of a complete set ([`Self::is_lower_bound`]
    /// `false`: mode G's recorded environment), none of a set that may hold refused
    /// declarations (a wrapper that does not forward the question concludes nothing from a
    /// hit).
    ///
    /// ```
    /// use oxilean_syntax::env::names::Declarations;
    /// use oxilean_syntax::name::Name;
    ///
    /// struct One(bool);
    /// impl Declarations for One {
    ///     fn contains(&self, n: &Name) -> bool { *n == Name::dotted("p") }
    ///     fn contains_decl(&self, n: &Name) -> bool { self.contains(n) }
    ///     fn is_protected(&self, _: &Name) -> bool { false }
    ///     fn aliases(&self, _: &Name, _: bool) -> Vec<Name> { Vec::new() }
    ///     fn private_candidates(&self, _: &Name) -> Vec<Name> { Vec::new() }
    ///     fn is_lower_bound(&self) -> bool { self.0 }
    /// }
    /// // A complete set: every constant it holds is certain.
    /// assert!(One(false).contains_imported(&Name::dotted("p")));
    /// assert!(!One(false).contains_imported(&Name::dotted("q")));
    /// // A set that may hold declarations Lean refused answers for itself; the default
    /// // concludes nothing.
    /// assert!(!One(true).contains_imported(&Name::dotted("p")));
    /// ```
    fn contains_imported(&self, name: &Name) -> bool {
        !self.is_lower_bound() && self.contains_decl(name)
    }
    /// Step S4v, sixth run: the new declaration `name` meets the constant `held` of the file
    /// (the name or its other form): Lean refused one of the two declarations and the text
    /// does not show which, so the environment records the named gap
    /// ([`super::generated::DoubtRule::Redeclared`]). The default records nothing (a complete
    /// environment, where the refusal is Lean's).
    ///
    /// ```
    /// use oxilean_syntax::env::generated::AbsentSite;
    /// use oxilean_syntax::env::names::Declarations;
    /// use oxilean_syntax::name::Name;
    /// use std::cell::RefCell;
    ///
    /// struct Log(RefCell<Vec<(Name, Name)>>);
    /// impl Declarations for Log {
    ///     fn contains(&self, _: &Name) -> bool { true }
    ///     fn contains_decl(&self, _: &Name) -> bool { true }
    ///     fn is_protected(&self, _: &Name) -> bool { false }
    ///     fn aliases(&self, _: &Name, _: bool) -> Vec<Name> { Vec::new() }
    ///     fn private_candidates(&self, _: &Name) -> Vec<Name> { Vec::new() }
    ///     fn note_redeclared(&self, name: &Name, held: &Name, _: AbsentSite) {
    ///         self.0.borrow_mut().push((name.clone(), held.clone()));
    ///     }
    /// }
    /// let log = Log(RefCell::new(Vec::new()));
    /// let p = Name::dotted("p");
    /// log.note_redeclared(&p, &p, AbsentSite::ParserDef);
    /// assert_eq!(log.0.borrow().len(), 1);
    /// ```
    fn note_redeclared(&self, name: &Name, held: &Name, site: super::generated::AbsentSite) {
        let _ = (name, held, site);
    }
    /// Step S4v: `true` when the declaration set may lack constants Lean holds (the mode-N
    /// header set [`super::FileDecls::generated`], called "a lower bound" since step S4t); the
    /// default `false` is a complete set (mode G's recorded environment, a caller's own). The
    /// name says less than it seems to: such a set is no lower bound of Lean's environment in
    /// the strict sense, since it holds the constants of the file that Lean refused (sixth
    /// run of step S4v; the presence class of the README).
    fn is_lower_bound(&self) -> bool {
        false
    }
}

/// Step S4v ([`super::generated`], finding B-F1): the declarations of `inner`, with every
/// `false` answer of `contains` / `contains_decl` told to `inner` as a conclusion from absence at
/// `site`. Resolving through it records every candidate the resolution passes over that Lean
/// may have generated (in Lean such a candidate stops `resolveGlobalName` at its level).
///
/// ```
/// use oxilean_syntax::env::generated::AbsentSite;
/// use oxilean_syntax::env::names::{resolve_global_name, Declarations, NotingDecls};
/// use oxilean_syntax::name::Name;
/// use oxilean_syntax::parser::OpenDecl;
/// use std::cell::RefCell;
///
/// struct One(RefCell<Vec<Name>>);
/// impl Declarations for One {
///     fn contains(&self, n: &Name) -> bool { *n == Name::dotted("p") }
///     fn contains_decl(&self, n: &Name) -> bool { self.contains(n) }
///     fn is_protected(&self, _: &Name) -> bool { false }
///     fn aliases(&self, _: &Name, _: bool) -> Vec<Name> { Vec::new() }
///     fn private_candidates(&self, _: &Name) -> Vec<Name> { Vec::new() }
///     fn note_absent(&self, n: &Name, _: AbsentSite) { self.0.borrow_mut().push(n.clone()) }
/// }
/// let one = One(RefCell::new(Vec::new()));
/// let noting = NotingDecls { inner: &one, site: AbsentSite::ParserName };
/// let none: Vec<OpenDecl> = Vec::new();
/// let found = resolve_global_name(&noting, &Name::dotted("A"), &none, &Name::dotted("p"));
/// assert_eq!(found.len(), 1);
/// // `A.p` was passed over.
/// assert_eq!(one.0.borrow().clone(), vec![Name::dotted("A.p")]);
/// ```
pub struct NotingDecls<'a> {
    /// The declarations asked.
    pub inner: &'a dyn Declarations,
    /// The site the misses are told as.
    pub site: super::generated::AbsentSite,
}

impl Declarations for NotingDecls<'_> {
    fn contains(&self, name: &Name) -> bool {
        let found = self.inner.contains(name);
        if !found {
            self.inner.note_absent(name, self.site);
        }
        found
    }

    fn contains_decl(&self, name: &Name) -> bool {
        let found = self.inner.contains_decl(name);
        if !found {
            self.inner.note_absent(name, self.site);
        }
        found
    }

    fn is_protected(&self, name: &Name) -> bool {
        self.inner.is_protected(name)
    }

    fn aliases(&self, alias: &Name, skip_protected: bool) -> Vec<Name> {
        self.inner.aliases(alias, skip_protected)
    }

    fn private_candidates(&self, name: &Name) -> Vec<Name> {
        self.inner.private_candidates(name)
    }

    fn rev_aliases(&self, target: &Name) -> Vec<Name> {
        self.inner.rev_aliases(target)
    }

    fn note_absent(&self, name: &Name, site: super::generated::AbsentSite) {
        self.inner.note_absent(name, site);
    }

    fn contains_imported(&self, name: &Name) -> bool {
        self.inner.contains_imported(name)
    }

    fn note_redeclared(&self, name: &Name, held: &Name, site: super::generated::AbsentSite) {
        self.inner.note_redeclared(name, held, site);
    }

    fn is_lower_bound(&self) -> bool {
        self.inner.is_lower_bound()
    }
}

/// One name Lean's resolution of an identifier can ask ([`each_asked`]).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct AskedName {
    /// The constant asked.
    pub(crate) name: Name,
    /// The number of trailing components of the identifier that are field accesses in the
    /// round of the loop that asks it (`0`: the whole identifier names the constant).
    pub(crate) fields: usize,
}

/// Where the enumeration of what Lean's resolution can ask reads open declarations (step S4v,
/// ninth run: the ones Lean may hold are made as they are read, so a reader that stops at its
/// first hit does not write out the others).
pub(crate) trait OpenSource {
    /// Hands the open declarations over in their order until `visit` breaks. `round`: the
    /// identifier being resolved; a source may leave out explicit entries whose identifier is
    /// neither `round` nor a prefix of it, which `resolveOpenDecls` passes over
    /// (`Lean/ResolveName.lean:192-197`). `None`: the simple entries are read, the explicit
    /// ones need not be complete.
    fn each_open(
        &mut self,
        round: Option<&Name>,
        visit: &mut dyn FnMut(&OpenDecl) -> ControlFlow<()>,
    ) -> ControlFlow<()>;
}

impl OpenSource for &[OpenDecl] {
    fn each_open(
        &mut self,
        _round: Option<&Name>,
        visit: &mut dyn FnMut(&OpenDecl) -> ControlFlow<()>,
    ) -> ControlFlow<()> {
        self.iter().try_for_each(visit)
    }
}

/// Which rounds of the projection loop [`each_asked`] runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Rounds {
    /// The first one: the names without a field access.
    Whole,
    /// All of them.
    All,
}

/// **Every name Lean's `resolveGlobalName` can ask for the identifier `id`** in the scope
/// (`ns`, `open_decls`), at any stage and whatever an earlier stage found (step S4v, sixth
/// run, findings F1 and F2 of the check of the fifth run).
///
/// [`resolve_global_name`] returns at its first hit, as Lean does. A conclusion that must
/// hold for Lean's hit cannot take the port's: the port holds constants Lean refused (a
/// declaration whose name is an inherited field, a type with a member Lean refuses, any
/// declaration whose header fails to elaborate, which no text shows), so the port can stop at
/// a stage where Lean goes on. This function stops nowhere and tests the presence of no
/// constant: it reads the text of the identifier, the current namespace, the open
/// declarations it is GIVEN and the alias table of `decls`, stage by stage as
/// `Lean/ResolveName.lean` of the pinned toolchain asks them. Whether the result is every
/// name LEAN can ask depends on those two tables (seventh run, findings F-a1 and F-a2 of the
/// check of the sixth run, below):
///
/// | stage | source | names asked for the round's identifier `id'` |
/// |---|---|---|
/// | the loop over the projection prefixes | `:214-231` (`loop p (s::projs)`, `:231`) | every stage below for `id`, then for each proper prefix of `id` with the cut components as the field list |
/// | the namespace walk | `resolveUsingNamespace`, `:163-168`, called at `:219` | for the current namespace and each of its prefixes down to the first component (`ns@(.str p _)`; the walk ends at a numeric component): the three rows of `resolveQualifiedName` |
/// | `resolveQualifiedName ns' id'` | `:151-160` | `ns' ++ id'` (`:152,156`); its private forms (`resolvePrivateName`, `:158`); every target of the alias `ns' ++ id'` (`getAliases`, `:154`) |
/// | the private forms | `resolvePrivateName`, `:135-148` | `mkPrivateName env n` (`:140`) and, in a `module`, `mkPrivateNameCore i.module n` for each `import all` (`:145-148`): [`Declarations::private_candidates`], computed from the module names |
/// | the exact name and `_root_` | `resolveExact`, `:171-179`, called at `:222` | for an `id'` that is not atomic: `id'` with the prefix `_root_` removed (`:174-175`) and its private forms (`:179`) |
/// | the identifier itself | `:225-226` | `id'` and its private forms |
/// | the open declarations | `resolveOpenDecls`, `:182-202`, called at `:227` | a simple `open N` whose `hiding` list does not hold `id'` (`:185`): the rows of `resolveQualifiedName N id'` (`:188`); an explicit one (`open N (x)`, `open N renaming x → y`: `OpenDecl.explicit y N.x`): its constant when `id'` is the opened identifier (`:192-193`), `id'` with that prefix replaced when it is a prefix of `id'` (`:194-197`) |
/// | the aliases | `getAliases`, `:102-109`, called at `:228` | every target of the alias `id'` (an `export N (x)` in the namespace `B` is the alias `B.x ↦ N.x`, `:72-75`) |
///
/// Wider than Lean where a test reads the environment: `skipProtected` (`:106-107,154,228`)
/// and the `isProtected` test of an atomic identifier (`:155`) are not applied, the exporting
/// guard of `resolvePrivateName` (`:139`) is not applied, and an alias target that is itself
/// an alias is followed (Lean's table maps an alias to declarations only, `elabExport`).
///
/// **The two tables (seventh run of step S4v).** The port's open declarations and `export`
/// aliases are built by the port's own stopping resolution (`resolveId`,
/// `Lean/Elab/Open.lean:39-44`; the namespace walk of `resolveNamespace`), which branches on
/// constants and namespaces Lean may not hold: behind one, Lean's entry is ANOTHER one, not a
/// missing or an extra one (real Lean: `pl_gen_tblopen`, `pl_gen_tblexport`,
/// `pl_gen_tblparent`). The sixth run's sentence here ("one the port holds and Lean lacks
/// only adds names") missed that case. So the step's readers do not pass the port's tables:
/// they pass the open declarations of the scope together with every one Lean can have
/// besides (`env::context::possible`), and a view of the declaration set whose alias
/// table holds every target Lean can have ([`super::FileDecls::lean_view`]); both are
/// computed in [`super::context`]'s `open` module, where the argument is. With the port's
/// own tables alone (the planted fault `TrackerFault::TablesReadAsLeans`) the result is what
/// the PORT's resolution could ask, not Lean's.
///
/// Ninth run: the names are handed to `visit` one by one, each once per round and in the
/// order of the table, until it breaks.
pub(crate) fn each_asked(
    decls: &dyn Declarations,
    ns: &Name,
    opens: &mut dyn OpenSource,
    id: &Name,
    rounds: Rounds,
    visit: &mut dyn FnMut(AskedName) -> ControlFlow<()>,
) {
    let view = id.extract_macro_scopes();
    let mut current = view.name.clone();
    let mut fields = 0usize;
    while let NameView::Str(prefix, _) = current.view() {
        let prefix = prefix.clone();
        let mut with_scopes = view.clone();
        with_scopes.name = current.clone();
        let mut round = Round {
            decls,
            id: with_scopes.review(),
            fields,
            asked: HashSet::new(),
            names: Vec::new(),
            visit: &mut *visit,
        };
        if round.run(ns, opens).is_break() || rounds == Rounds::Whole {
            return;
        }
        fields += 1;
        current = prefix;
    }
}

/// One round of [`each_asked`]: the names asked so far, each handed over once.
struct Round<'a> {
    decls: &'a dyn Declarations,
    /// The round's identifier, macro scopes included.
    id: Name,
    fields: usize,
    asked: HashSet<Name>,
    names: Vec<Name>,
    visit: &'a mut dyn FnMut(AskedName) -> ControlFlow<()>,
}

impl Round<'_> {
    fn ask(&mut self, name: Name) -> ControlFlow<()> {
        if !self.asked.insert(name.clone()) {
            return ControlFlow::Continue(());
        }
        self.names.push(name.clone());
        (self.visit)(AskedName {
            name,
            fields: self.fields,
        })
    }

    fn ask_all(&mut self, names: Vec<Name>) -> ControlFlow<()> {
        names.into_iter().try_for_each(|n| self.ask(n))
    }

    /// `getAliases env alias`.
    fn ask_aliases(&mut self, alias: &Name) -> ControlFlow<()> {
        let decls = self.decls;
        decls.each_alias(alias, &mut |n| self.ask(n))
    }

    /// `resolveQualifiedName ns' id'`.
    fn qualified(&mut self, ns: &Name) -> ControlFlow<()> {
        let resolved = ns.append(&self.id);
        self.ask_all(self.decls.private_candidates(&resolved))?;
        self.ask_aliases(&resolved)?;
        self.ask(resolved)
    }

    fn run(&mut self, ns: &Name, opens: &mut dyn OpenSource) -> ControlFlow<()> {
        let id = self.id.clone();
        // `resolveUsingNamespace`.
        let mut walk = ns.clone();
        while let NameView::Str(up, _) = walk.view() {
            let up = up.clone();
            self.qualified(&walk)?;
            walk = up;
        }
        // `resolveExact`.
        if !id.is_atomic() {
            let exact = id.replace_prefix(&Name::mk_simple("_root_"), &Name::anonymous());
            self.ask_all(self.decls.private_candidates(&exact))?;
            self.ask(exact)?;
        }
        // The identifier itself and its private forms.
        self.ask_all(self.decls.private_candidates(&id))?;
        self.ask(id.clone())?;
        // `resolveOpenDecls`.
        opens.each_open(Some(&id), &mut |decl| match decl {
            OpenDecl::Simple { ns, except } if !except.contains(&id) => self.qualified(ns),
            OpenDecl::Simple { .. } => ControlFlow::Continue(()),
            OpenDecl::Explicit {
                id: opened,
                decl_name,
            } => {
                if *opened == id {
                    self.ask(decl_name.clone())
                } else if opened.is_prefix_of(&id) {
                    self.ask(id.replace_prefix(opened, decl_name))
                } else {
                    ControlFlow::Continue(())
                }
            }
        })?;
        // `getAliases env id'`.
        self.ask_aliases(&id)?;
        // The targets of the targets (wider than Lean's table).
        let mut next = 0;
        while next < self.names.len() {
            let name = self.names[next].clone();
            self.ask_aliases(&name)?;
            next += 1;
        }
        ControlFlow::Continue(())
    }
}

/// [`each_asked`] over a list of open declarations, all rounds, as a list.
pub(crate) fn resolution_asks(
    decls: &dyn Declarations,
    ns: &Name,
    open_decls: &[OpenDecl],
    id: &Name,
) -> Vec<AskedName> {
    let mut out = Vec::new();
    let mut opens = open_decls;
    each_asked(decls, ns, &mut opens, id, Rounds::All, &mut |a| {
        out.push(a);
        ControlFlow::Continue(())
    });
    out
}

/// The fifth run's touched set (step S4v, finding A1), kept for the planted fault
/// `TrackerFault::TouchedStopsAtFirstHit` only: the names the port's own stopping resolution
/// ([`resolve_global_name`]) asks or finds for `id`. It is NOT every name Lean can ask: the
/// port's set holds constants Lean refused, so the port stops where Lean goes on (finding F1
/// of the check of the fifth run; [`resolution_asks`] is the repair).
#[cfg(feature = "instrument-faults")]
pub(crate) fn resolution_candidates(
    decls: &dyn Declarations,
    ns: &Name,
    open_decls: &[OpenDecl],
    id: &Name,
) -> Vec<Name> {
    let asking = AskedDecls {
        inner: decls,
        asked: std::cell::RefCell::new(Vec::new()),
    };
    let found = resolve_global_name(&asking, ns, open_decls, id);
    let mut out = asking.asked.into_inner();
    out.extend(found.into_iter().map(|(n, _)| n));
    let users: Vec<Name> = out
        .iter()
        .filter(|n| crate::command::names::is_private_name(n))
        .map(crate::command::names::private_to_user_name)
        .collect();
    out.extend(users);
    erase_dups(out)
}

/// The declarations of `inner`, with every name the resolution asks kept
/// ([`resolution_candidates`]).
#[cfg(feature = "instrument-faults")]
struct AskedDecls<'a> {
    inner: &'a dyn Declarations,
    asked: std::cell::RefCell<Vec<Name>>,
}

#[cfg(feature = "instrument-faults")]
impl AskedDecls<'_> {
    fn keep(&self, name: &Name) {
        self.asked.borrow_mut().push(name.clone());
    }
}

#[cfg(feature = "instrument-faults")]
impl Declarations for AskedDecls<'_> {
    fn contains(&self, name: &Name) -> bool {
        self.keep(name);
        self.inner.contains(name)
    }

    fn contains_decl(&self, name: &Name) -> bool {
        self.keep(name);
        self.inner.contains_decl(name)
    }

    fn is_protected(&self, name: &Name) -> bool {
        self.inner.is_protected(name)
    }

    fn aliases(&self, alias: &Name, skip_protected: bool) -> Vec<Name> {
        let found = self.inner.aliases(alias, skip_protected);
        for n in &found {
            self.keep(n);
        }
        found
    }

    fn private_candidates(&self, name: &Name) -> Vec<Name> {
        let found = self.inner.private_candidates(name);
        for n in &found {
            self.keep(n);
        }
        found
    }

    fn rev_aliases(&self, target: &Name) -> Vec<Name> {
        self.inner.rev_aliases(target)
    }

    fn is_lower_bound(&self) -> bool {
        self.inner.is_lower_bound()
    }
}

/// `Lean.unresolveNameGlobal? n₀` with `fullNames := false`, `allowHorizAliases := false` and
/// no filter (`Lean/ResolveName.lean`, lines 645-682): the shortest suffix of `n₀` (without its
/// private prefix) that [`resolve_global_name`] resolves to `n₀` alone, tried first from the
/// aliases of `n₀` whose prefix is a prefix of its own, then from `_root_ ++ n₀`; `None` when
/// none resolves.
///
/// ```
/// use oxilean_syntax::env::names::{unresolve_name_global, Declarations};
/// use oxilean_syntax::name::Name;
/// use oxilean_syntax::parser::OpenDecl;
///
/// struct One;
/// impl Declarations for One {
///     fn contains(&self, n: &Name) -> bool { *n == Name::dotted("A.B.c") }
///     fn contains_decl(&self, n: &Name) -> bool { self.contains(n) }
///     fn is_protected(&self, _: &Name) -> bool { false }
///     fn aliases(&self, _: &Name, _: bool) -> Vec<Name> { Vec::new() }
///     fn private_candidates(&self, _: &Name) -> Vec<Name> { Vec::new() }
/// }
/// let c = Name::dotted("A.B.c");
/// let none: Vec<OpenDecl> = Vec::new();
/// assert_eq!(unresolve_name_global(&One, &Name::anonymous(), &none, &c), Some(c.clone()));
/// // Inside `namespace A.B`, `c` is enough.
/// assert_eq!(
///     unresolve_name_global(&One, &Name::dotted("A.B"), &none, &c),
///     Some(Name::mk_simple("c"))
/// );
/// ```
pub fn unresolve_name_global(
    decls: &dyn Declarations,
    ns: &Name,
    open_decls: &[OpenDecl],
    n0: &Name,
) -> Option<Name> {
    let view = n0.extract_macro_scopes();
    let n1 = crate::command::names::private_to_user_name(&view.name);
    let try_resolve = |with_scopes: Option<&MacroScopesView>, n: &Name| -> Option<Name> {
        let candidate = match with_scopes {
            Some(v) => {
                let mut v = v.clone();
                v.name = n.clone();
                v.review()
            }
            None => n.clone(),
        };
        match resolve_global_name(decls, ns, open_decls, &candidate).as_slice() {
            [(found, _)] if found == n0 => Some(candidate),
            _ => None,
        }
    };
    let unresolve_core = |with_scopes: Option<&MacroScopesView>, n: &Name| -> Option<Name> {
        if n.has_macro_scopes() {
            return None;
        }
        let n = crate::command::names::private_to_user_name(n);
        let mut candidate = Name::anonymous();
        for component in n.components().iter().rev() {
            let atom = match component {
                NameComponent::Str(s) => Name::mk_simple(s),
                NameComponent::Num(i) => Name::mk_num(&Name::anonymous(), *i),
            };
            candidate = atom.append(&candidate);
            if let Some(found) = try_resolve(with_scopes, &candidate) {
                return Some(found);
            }
        }
        None
    };
    let n1_prefix = n1.get_prefix();
    for alias in decls.rev_aliases(n0) {
        if alias.get_prefix().is_prefix_of(&n1_prefix) {
            if let Some(found) = unresolve_core(None, &alias) {
                return Some(found);
            }
        }
    }
    unresolve_core(Some(&view), &Name::mk_simple("_root_").append(&n1))
}

fn resolve_private(decls: &dyn Declarations, name: &Name) -> Option<Name> {
    decls
        .private_candidates(name)
        .into_iter()
        .find(|n| decls.contains_decl(n))
}

/// `resolveQualifiedName env ns id`.
fn resolve_qualified(decls: &dyn Declarations, ns: &Name, id: &Name) -> Vec<Name> {
    let resolved = ns.append(id);
    let mut aliases = decls.aliases(&resolved, id.is_atomic());
    if !id.is_atomic() || !decls.is_protected(&resolved) {
        if decls.contains_decl(&resolved) {
            aliases.insert(0, resolved);
            return aliases;
        }
        if let Some(private) = resolve_private(decls, &resolved) {
            aliases.insert(0, private);
            return aliases;
        }
    }
    aliases
}

/// `resolveUsingNamespace env id ns`: the innermost enclosing namespace that resolves `id`.
fn resolve_using_namespace(decls: &dyn Declarations, id: &Name, ns: &Name) -> Vec<Name> {
    let mut ns = ns.clone();
    loop {
        let prefix = match ns.view() {
            NameView::Str(prefix, _) => prefix.clone(),
            _ => return Vec::new(),
        };
        let found = resolve_qualified(decls, &ns, id);
        if !found.is_empty() {
            return found;
        }
        ns = prefix;
    }
}

/// `resolveExact env id`.
fn resolve_exact(decls: &dyn Declarations, id: &Name) -> Option<Name> {
    if id.is_atomic() {
        return None;
    }
    let resolved = id.replace_prefix(&Name::mk_simple("_root_"), &Name::anonymous());
    if decls.contains_decl(&resolved) {
        Some(resolved)
    } else {
        resolve_private(decls, &resolved)
    }
}

/// `resolveOpenDecls env id openDecls resolvedIds`.
fn resolve_open_decls(
    decls: &dyn Declarations,
    id: &Name,
    open_decls: &[OpenDecl],
    mut resolved: Vec<Name>,
) -> Vec<Name> {
    for decl in open_decls {
        match decl {
            OpenDecl::Simple { ns, except } => {
                if except.contains(id) {
                    continue;
                }
                let mut found = resolve_qualified(decls, ns, id);
                found.extend(resolved);
                resolved = found;
            }
            OpenDecl::Explicit {
                id: opened,
                decl_name,
            } => {
                if opened == id {
                    resolved.insert(0, decl_name.clone());
                } else if opened.is_prefix_of(id) {
                    let candidate = id.replace_prefix(opened, decl_name);
                    // `env.contains`, not `containsDeclOrReserved` (`resolveOpenDecls`).
                    if decls.contains(&candidate) {
                        resolved.insert(0, candidate);
                    }
                }
            }
        }
    }
    resolved
}

fn erase_dups(names: Vec<Name>) -> Vec<Name> {
    let mut out: Vec<Name> = Vec::with_capacity(names.len());
    for n in names {
        if !out.contains(&n) {
            out.push(n);
        }
    }
    out
}

/// `Lean.ResolveName.resolveGlobalName env opts ns openDecls id`: the declarations `id` can
/// denote, each with the field accesses that follow it. The macro scopes of `id` belong to the
/// constant, not to the projections.
pub fn resolve_global_name(
    decls: &dyn Declarations,
    ns: &Name,
    open_decls: &[OpenDecl],
    id: &Name,
) -> Vec<(Name, Vec<String>)> {
    let view = id.extract_macro_scopes();
    let mut current = view.name.clone();
    let mut projs: Vec<String> = Vec::new();
    loop {
        let (prefix, last) = match current.view() {
            NameView::Str(prefix, s) => (prefix.clone(), s.to_owned()),
            _ => return Vec::new(),
        };
        let mut with_scopes = view.clone();
        with_scopes.name = current.clone();
        let id = with_scopes.review();
        let found = resolve_using_namespace(decls, &id, ns);
        if !found.is_empty() {
            return erase_dups(found)
                .into_iter()
                .map(|n| (n, projs.clone()))
                .collect();
        }
        if let Some(exact) = resolve_exact(decls, &id) {
            return vec![(exact, projs)];
        }
        let mut resolved = if decls.contains_decl(&id) {
            vec![id.clone()]
        } else {
            Vec::new()
        };
        if let Some(private) = resolve_private(decls, &id) {
            resolved.insert(0, private);
        }
        let resolved = resolve_open_decls(decls, &id, open_decls, resolved);
        let mut all = decls.aliases(&id, id.is_atomic());
        all.extend(resolved);
        if !all.is_empty() {
            return erase_dups(all)
                .into_iter()
                .map(|n| (n, projs.clone()))
                .collect();
        }
        projs.insert(0, last);
        current = prefix;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Decls(Vec<Name>);

    impl Declarations for Decls {
        fn contains(&self, name: &Name) -> bool {
            self.0.contains(name)
        }
        fn contains_decl(&self, name: &Name) -> bool {
            self.0.contains(name)
        }
        fn is_protected(&self, _name: &Name) -> bool {
            false
        }
        fn aliases(&self, _alias: &Name, _skip_protected: bool) -> Vec<Name> {
            Vec::new()
        }
        fn private_candidates(&self, _name: &Name) -> Vec<Name> {
            Vec::new()
        }
    }

    #[test]
    fn namespaces_register_prefixes() {
        let mut set = NamespaceSet::from_imported(HashSet::from([Name::dotted("A")]));
        set.register(&Name::dotted("A.B.C"));
        assert!(set.contains(&Name::dotted("A.B")));
        assert!(set.contains(&Name::dotted("A.B.C")));
        assert_eq!(set.own_len(), 2);
        assert!(!set.register_one(&Name::dotted("A")));
        // The anonymous name is a namespace once registered (`open _root_`).
        assert!(set.register_one(&Name::anonymous()));
        assert!(set.contains(&Name::anonymous()));
        assert!(set.register_one(&Name::dotted("X.Y")));
        assert!(!set.contains(&Name::dotted("X")));
    }

    #[test]
    fn module_namespaces_follow_loaded_modules() {
        let mut index = ModuleNamespaces::new();
        index.add(
            &Name::dotted("M.A"),
            [Name::dotted("P"), Name::dotted("P.Q")],
        );
        index.add(
            &Name::dotted("M.B"),
            [Name::dotted("P.Q"), Name::dotted("R")],
        );
        let index = Arc::new(index);
        let only_a = index.loaded_mask(&|m: &Name| *m == Name::dotted("M.A"));
        let set = NamespaceSet::from_modules(index.clone(), only_a);
        assert!(set.contains(&Name::dotted("P.Q")));
        assert!(!set.contains(&Name::dotted("R")));
        assert!(set.is_imported(&Name::dotted("P")));
        let regs: Vec<String> = index
            .registered_by(&Name::dotted("P.Q"))
            .map(|m| m.to_string())
            .collect();
        assert_eq!(regs, ["M.A", "M.B"]);
    }

    #[test]
    fn global_resolution_order() {
        let d = Decls(vec![
            Name::dotted("A.B.x"),
            Name::dotted("A.x"),
            Name::dotted("x"),
            Name::dotted("O.y"),
            Name::dotted("z"),
        ]);
        let x = Name::dotted("x");
        // The innermost enclosing namespace wins.
        assert_eq!(
            resolve_global_name(&d, &Name::dotted("A.B"), &[], &x),
            vec![(Name::dotted("A.B.x"), vec![])]
        );
        // Open declarations, newest first in the list given; the root name last.
        let open = [OpenDecl::Simple {
            ns: Name::dotted("O"),
            except: vec![],
        }];
        assert_eq!(
            resolve_global_name(&d, &Name::anonymous(), &open, &Name::dotted("y")),
            vec![(Name::dotted("O.y"), vec![])]
        );
        // Field access: `z.f` resolves to `z` with the projection `f`.
        assert_eq!(
            resolve_global_name(&d, &Name::anonymous(), &[], &Name::dotted("z.f")),
            vec![(Name::dotted("z"), vec!["f".to_owned()])]
        );
        // `_root_` names the root namespace.
        assert_eq!(
            resolve_global_name(&d, &Name::dotted("A"), &[], &Name::dotted("_root_.x")),
            vec![(Name::dotted("x"), vec![])]
        );
    }
}
