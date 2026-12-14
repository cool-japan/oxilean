//! **Namespaces and parser-typed constants** of an environment, and Lean's global name
//! resolution over them.
//!
//! * [`NamespaceSet`]: `env.isNamespace`. The namespaces of the imported modules whose data is
//!   loaded ([`crate::module::ImportedModule::has_data`]: a `module` file sees its direct
//!   imports and, behind them, public imports only), plus what the file registers.
//! * [`ConstTable`]: the parser-typed constants (`Parser`, `TrailingParser`, `ParserDescr`,
//!   `TrailingParserDescr`) with their module.
//! * [`resolve_global_name`]: a port of `Lean.ResolveName.resolveGlobalName`.

use super::ParserConstInfo;
use crate::name::{MacroScopesView, Name, NameComponent, NameView};
use crate::parser::OpenDecl;
use std::collections::{HashMap, HashSet};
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
    own: Arc<HashSet<Name>>,
}

impl NamespaceSet {
    /// The set of the given imported namespaces.
    pub fn from_imported(imported: HashSet<Name>) -> NamespaceSet {
        NamespaceSet {
            imported: Imported::Set(Arc::new(imported)),
            own: Arc::new(HashSet::new()),
        }
    }

    /// The same imported set, shared, with no namespace of the file.
    pub fn with_shared(imported: Arc<HashSet<Name>>) -> NamespaceSet {
        NamespaceSet {
            imported: Imported::Set(imported),
            own: Arc::new(HashSet::new()),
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
            own: Arc::new(HashSet::new()),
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
            Arc::make_mut(&mut self.own).insert(current);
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
        Arc::make_mut(&mut self.own).insert(ns.clone())
    }

    /// `env.isNamespace ns`.
    pub fn contains(&self, ns: &Name) -> bool {
        self.own.contains(ns)
            || match &self.imported {
                Imported::Set(set) => set.contains(ns),
                Imported::Modules { index, loaded } => index.contains_loaded(ns, loaded),
            }
    }

    /// `true` when `ns` is a namespace because an imported module registered it.
    pub fn is_imported(&self, ns: &Name) -> bool {
        match &self.imported {
            Imported::Set(set) => set.contains(ns),
            Imported::Modules { index, loaded } => index.contains_loaded(ns, loaded),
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
    /// with `namespace`, of the namespace) tells the environment, which records it when Lean may
    /// have generated the name. The default records nothing (an environment that is complete,
    /// as mode G's recorded one).
    fn note_absent(&self, name: &Name, namespace: bool) {
        let _ = (name, namespace);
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
