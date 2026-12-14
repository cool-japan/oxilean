//! **The declarations of an environment as name resolution sees them**: which constants exist,
//! which are `protected`, and the aliases `export` added (`Lean.aliasExtension`).
//!
//! Name resolution asks the environment three questions about declarations
//! (`Lean/ResolveName.lean`, `Lean/Elab/Open.lean`): does a constant exist (`env.contains`), is
//! it `protected` (`isProtected`), and which declarations were exported under a name
//! (`getAliases`). [`super::names::Declarations`] is that interface; this module implements it
//! for the imports of a file ([`ImportedDecls`], built once per environment from per-module data)
//! and for the declarations of the file itself ([`OwnDecls`], built from the trees of the
//! commands before the one being parsed), and joins the two ([`FileDecls`]).
//!
//! # Visibility of imported constants
//!
//! A file sees the constants of a module only when it loads the module's data
//! ([`crate::module::ImportedModule::has_data`]). A file that is a `module` loads the exported
//! part of a module (its `.olean` file: the public declarations), unless it imports the module
//! with `import all`, which loads the private part as well; a file that is not a `module` loads
//! every part ([`ModuleView`]). Aliases come with the module's data at every level.
//!
//! # Not here
//!
//! `containsDeclOrReserved` also accepts the **reserved names** of Lean's reserved-name
//! predicates (equation lemmas `f.eq_1`, `f.eq_def`, `f.induct`, …): a name for which a
//! predicate holds counts as declared before the declaration is realized. The predicates read
//! the definitions themselves (whether `f` is a safe definition, a structural recursion, …),
//! which the data has not; [`is_reserved_name_candidate`] says whether a name can be one at all
//! (the predicates' `isCandidate` on the last component), so that a caller can count where the
//! difference could matter.

use super::names::Declarations;
use super::view::mk_private_name;
use crate::name::{Name, NameView};
use std::collections::HashMap;
use std::sync::Arc;

/// The flags of one constant of one module.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DeclFlags {
    /// `isProtected`.
    pub protected: bool,
    /// The constant is in the module's exported part (`.olean`).
    pub exported: bool,
}

/// The declarations of the modules of an environment, per module (the side files
/// `<env>.declnames.tsv` and `<env>.exports.jsonl` of the grammar dump): built once and shared by
/// every file of the environment.
#[derive(Clone, Debug, Default)]
pub struct ModuleDecls {
    modules: Vec<Name>,
    module_ids: HashMap<Name, u32>,
    consts: HashMap<Name, Vec<(u32, DeclFlags)>>,
    /// alias → (module, target), in the order the entries were added.
    aliases: HashMap<Name, Vec<(u32, Name)>>,
}

impl ModuleDecls {
    /// The empty index.
    pub fn new() -> ModuleDecls {
        ModuleDecls::default()
    }

    /// The identifier of `module`, added if it is new.
    pub fn intern(&mut self, module: &Name) -> u32 {
        if let Some(id) = self.module_ids.get(module) {
            return *id;
        }
        let id = u32::try_from(self.modules.len()).unwrap_or(u32::MAX);
        self.modules.push(module.clone());
        self.module_ids.insert(module.clone(), id);
        id
    }

    /// Records the constant `name` of `module`.
    pub fn add_const(&mut self, module: u32, name: Name, flags: DeclFlags) {
        let list = self.consts.entry(name).or_default();
        if !list.iter().any(|(m, _)| *m == module) {
            list.push((module, flags));
        }
    }

    /// Records the `export` alias `alias ↦ target` of `module` (`aliasExtension` entry).
    pub fn add_alias(&mut self, module: u32, alias: Name, target: Name) {
        self.aliases
            .entry(alias)
            .or_default()
            .push((module, target));
    }

    /// The modules known to the index, in the order they were first added.
    pub fn modules(&self) -> &[Name] {
        &self.modules
    }

    /// The number of distinct constant names.
    pub fn len(&self) -> usize {
        self.consts.len()
    }

    /// `true` when no constant is recorded.
    pub fn is_empty(&self) -> bool {
        self.consts.is_empty()
    }

    /// The number of alias names.
    pub fn alias_count(&self) -> usize {
        self.aliases.len()
    }

    /// Whether a module of the index declares `name`.
    pub fn contains_const(&self, name: &Name) -> bool {
        self.consts.contains_key(name)
    }
}

/// How a file sees the constants of one module.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ModuleView {
    /// The module's data is not loaded.
    #[default]
    Hidden,
    /// The exported part (a `module` file's ordinary import).
    Exported,
    /// Every part (`import all`, or a file that is not a `module`).
    All,
}

/// The imported declarations a file sees: the shared index with the view of each module.
#[derive(Clone, Debug, Default)]
pub struct ImportedDecls {
    index: Arc<ModuleDecls>,
    views: Arc<[ModuleView]>,
}

impl ImportedDecls {
    /// The declarations of `index` as seen through `view` (called once per module of the index,
    /// in [`ModuleDecls::modules`] order).
    pub fn new(index: Arc<ModuleDecls>, view: &dyn Fn(&Name) -> ModuleView) -> ImportedDecls {
        let views: Arc<[ModuleView]> = index.modules.iter().map(view).collect();
        ImportedDecls { index, views }
    }

    fn view(&self, module: u32) -> ModuleView {
        self.views
            .get(module as usize)
            .copied()
            .unwrap_or(ModuleView::Hidden)
    }

    fn visible(&self, name: &Name) -> Option<DeclFlags> {
        self.index.consts.get(name).and_then(|list| {
            list.iter().find_map(|(m, f)| match self.view(*m) {
                ModuleView::All => Some(*f),
                ModuleView::Exported if f.exported => Some(*f),
                _ => None,
            })
        })
    }

    /// The modules that declare `name` and whose declarations this view sees (step S4l, entry
    /// 2: the module of a candidate of a dynamic quotation's resolution).
    pub fn declaring_modules(&self, name: &Name) -> Vec<Name> {
        let Some(list) = self.index.consts.get(name) else {
            return Vec::new();
        };
        list.iter()
            .filter(|(m, f)| match self.view(*m) {
                ModuleView::All => true,
                ModuleView::Exported => f.exported,
                _ => false,
            })
            .filter_map(|(m, _)| self.index.modules.get(*m as usize).cloned())
            .collect()
    }

    /// The indices of the modules that declare `name` and whose declarations this view sees.
    fn declaring_module_indices(&self, name: &Name) -> Vec<u32> {
        let Some(list) = self.index.consts.get(name) else {
            return Vec::new();
        };
        list.iter()
            .filter(|(m, f)| match self.view(*m) {
                ModuleView::All => true,
                ModuleView::Exported => f.exported,
                _ => false,
            })
            .map(|(m, _)| *m)
            .collect()
    }

    /// `env.contains name` for the imported part.
    pub fn contains(&self, name: &Name) -> bool {
        self.visible(name).is_some()
    }

    /// `isProtected` for the imported part.
    pub fn is_protected(&self, name: &Name) -> bool {
        self.visible(name).is_some_and(|f| f.protected)
    }

    /// The targets of the alias `alias` in loaded modules, newest first (`addAliasEntry` conses
    /// a new target to the front).
    pub fn aliases(&self, alias: &Name) -> Vec<Name> {
        let mut out: Vec<Name> = Vec::new();
        if let Some(list) = self.index.aliases.get(alias) {
            for (m, target) in list {
                if self.view(*m) != ModuleView::Hidden && !out.contains(target) {
                    out.insert(0, target.clone());
                }
            }
        }
        out
    }

    /// The aliases of `target` in loaded modules (`getRevAliases`), sorted by their text.
    pub fn rev_aliases(&self, target: &Name) -> Vec<Name> {
        let mut out: Vec<Name> = self
            .index
            .aliases
            .iter()
            .filter(|(_, list)| {
                list.iter()
                    .any(|(m, t)| t == target && self.view(*m) != ModuleView::Hidden)
            })
            .map(|(alias, _)| alias.clone())
            .collect();
        out.sort_by_key(|a| a.to_string());
        out
    }
}

/// The declarations of the file itself, from the trees of the commands elaborated so far: the
/// constants (with their `protected` flag) and the aliases of its `export` commands. Cloning
/// shares (a snapshot).
#[derive(Clone, Debug, Default)]
pub struct OwnDecls {
    consts: Arc<HashMap<Name, bool>>,
    aliases: Arc<HashMap<Name, Vec<Name>>>,
}

impl OwnDecls {
    /// The declarations without those `is_private` holds for (the public part of the file's
    /// own declarations, which exporting sees: `VisibilityMap.get`, `Lean/Environment.lean`,
    /// line 722); an alias keeps only its targets that stay.
    pub(crate) fn without(&self, is_private: &dyn Fn(&Name) -> bool) -> OwnDecls {
        let consts: HashMap<Name, bool> = self
            .consts
            .iter()
            .filter(|(n, _)| !is_private(n))
            .map(|(n, p)| (n.clone(), *p))
            .collect();
        let aliases: HashMap<Name, Vec<Name>> = self
            .aliases
            .iter()
            .filter_map(|(a, ts)| {
                let ts: Vec<Name> = ts.iter().filter(|t| !is_private(t)).cloned().collect();
                (!ts.is_empty()).then(|| (a.clone(), ts))
            })
            .collect();
        OwnDecls {
            consts: Arc::new(consts),
            aliases: Arc::new(aliases),
        }
    }

    /// Adds the constant `name` (`addDecl`); `true` when it is new.
    pub fn add_const(&mut self, name: Name, protected: bool) -> bool {
        if self.consts.contains_key(&name) {
            return false;
        }
        Arc::make_mut(&mut self.consts).insert(name, protected);
        true
    }

    /// `addAlias env alias target` (`addAliasEntry`: a new target goes to the front).
    pub fn add_alias(&mut self, alias: Name, target: Name) {
        let list = Arc::make_mut(&mut self.aliases).entry(alias).or_default();
        if !list.contains(&target) {
            list.insert(0, target);
        }
    }

    /// The number of constants.
    pub fn len(&self) -> usize {
        self.consts.len()
    }

    /// `true` when the file declared nothing yet.
    pub fn is_empty(&self) -> bool {
        self.consts.is_empty()
    }

    /// The constants of the file, in no particular order.
    pub fn names(&self) -> impl Iterator<Item = &Name> {
        self.consts.keys()
    }

    /// The `export` aliases of the file as `(alias, target)` pairs, in no particular order.
    pub fn alias_pairs(&self) -> impl Iterator<Item = (&Name, &Name)> {
        self.aliases
            .iter()
            .flat_map(|(a, ts)| ts.iter().map(move |t| (a, t)))
    }
}

/// The declarations a command of a file sees: the imported ones and the file's own so far.
#[derive(Clone, Debug, Default)]
pub struct FileDecls {
    /// The imports.
    pub imported: ImportedDecls,
    /// The file's own.
    pub own: OwnDecls,
    /// `env.mainModule`, for `mkPrivateName`.
    pub main_module: Name,
    /// The modules imported with `import all`, in header order (`resolvePrivateName` tries their
    /// private names in this order).
    pub import_all: Arc<[Name]>,
    /// The file is a `module` (`env.header.isModule`): only then are the private names of the
    /// `import all` modules tried.
    pub is_module: bool,
    /// Step S4t ([`super::generated`]): the predicate "possibly generated" and its record, set
    /// only by the mode-N header; `None` (mode G, a caller's own environment) records nothing.
    pub generated: Option<super::generated::GeneratedDoubt>,
}

impl FileDecls {
    /// Who declared the constant `c` when it is the file's or a module's whose declaration set
    /// is a lower bound (step S4t): `the file`, the module; `None` otherwise.
    fn lower_bound_declarer(&self, c: &Name) -> Option<String> {
        if self.own.consts.contains_key(c) {
            return Some("the file".to_string());
        }
        let flags = &self.generated.as_ref()?.lower_bound;
        self.imported
            .declaring_module_indices(c)
            .into_iter()
            .find(|m| flags.get(*m as usize).copied().unwrap_or(false))
            .and_then(|m| self.imported.index.modules.get(m as usize))
            .map(|m| format!("the module `{m}`"))
    }

    /// Step S4t: a `false` answer about the constant `name` (or, with `namespace`, the
    /// namespace) is recorded when the name is possibly generated ([`super::generated`]).
    pub fn record_absent(&self, name: &Name, namespace: bool) {
        let Some(doubt) = &self.generated else {
            return;
        };
        let declared = |c: &Name| self.lower_bound_declarer(c);
        let why = if namespace {
            doubt.namespace_possibly_generated(name, &declared)
        } else {
            doubt.possibly_generated(name, &declared)
        };
        if let Some(generator) = why {
            doubt.record(super::generated::DoubtHit {
                name: name.clone(),
                namespace,
                generator,
            });
        }
    }

    /// Where `name` is declared (step S4l, entry 2): `None` for the file's own declaration,
    /// `Some(m)` for every imported module that declares it and is seen.
    pub fn declaring_modules(&self, name: &Name) -> Vec<Option<Name>> {
        let mut out: Vec<Option<Name>> = Vec::new();
        if self.own.consts.contains_key(name) {
            out.push(None);
        }
        out.extend(self.imported.declaring_modules(name).into_iter().map(Some));
        out
    }
}

impl Declarations for FileDecls {
    fn contains(&self, name: &Name) -> bool {
        self.own.consts.contains_key(name) || self.imported.contains(name)
    }

    fn note_absent(&self, name: &Name, namespace: bool) {
        self.record_absent(name, namespace);
    }

    /// `containsDeclOrReserved` without the reserved-name predicates (module documentation).
    fn contains_decl(&self, name: &Name) -> bool {
        self.contains(name)
    }

    fn is_protected(&self, name: &Name) -> bool {
        match self.own.consts.get(name) {
            Some(p) => *p,
            None => self.imported.is_protected(name),
        }
    }

    fn aliases(&self, alias: &Name, skip_protected: bool) -> Vec<Name> {
        let mut out: Vec<Name> = self.own.aliases.get(alias).cloned().unwrap_or_default();
        for t in self.imported.aliases(alias) {
            if !out.contains(&t) {
                out.push(t);
            }
        }
        if skip_protected {
            out.retain(|t| !self.is_protected(t));
        }
        out
    }

    fn rev_aliases(&self, target: &Name) -> Vec<Name> {
        let mut out = self.imported.rev_aliases(target);
        for (alias, targets) in self.own.aliases.iter() {
            if targets.contains(target) && !out.contains(alias) {
                out.push(alias.clone());
            }
        }
        out.sort_by_key(|a| a.to_string());
        out
    }

    fn private_candidates(&self, name: &Name) -> Vec<Name> {
        let mut out = vec![mk_private_name(&self.main_module, name)];
        if self.is_module {
            out.extend(self.import_all.iter().map(|m| mk_private_name(m, name)));
        }
        out
    }
}

/// Whether the last component of `name` is a candidate of one of the reserved-name predicates
/// the pinned toolchain registers (`registerReservedNamePredicate`, the `isCandidate` part):
/// `eq_<n>`, `eq_def`, `eq_unfold` (`Meta/Eqns.lean`, `isEqnLikeSuffix`); `eq_<n>`, `splitter`
/// and `congr_eq_<n>` (`Meta/Match/MatchEqs.lean`); `induct`, `induct_unfolding`,
/// `mutual_induct`, `mutual_induct_unfolding`, `fun_cases`, `fun_cases_unfolding`
/// (`Meta/Tactic/FunInd.lean`); `hinj` (`Meta/Injective.lean`, `Meta/CtorIdxHInj.lean`);
/// `congr_simp`, `hcongr_<n>` (`Meta/CongrTheorems.lean`); a suffix ending in `_spec` or
/// containing `_spec_` (`Meta/MethodSpecs.lean`, `isSpecThmLikeSuffixCandidate`);
/// `enumToBitVec`, `eq_iff_enumToBitVec_eq`, `enumToBitVec_le`, `eq_cond_enumToBitVec`
/// (`Meta/Tactic/BVDecide/Normalize/Enums.lean`). `<n>` is a natural number (`String.isNat`).
pub fn is_reserved_name_candidate(name: &Name) -> bool {
    let NameView::Str(_, s) = name.view() else {
        return false;
    };
    let numbered = |prefix: &str| {
        s.strip_prefix(prefix)
            .is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()))
    };
    matches!(
        s,
        "eq_def"
            | "eq_unfold"
            | "splitter"
            | "induct"
            | "induct_unfolding"
            | "mutual_induct"
            | "mutual_induct_unfolding"
            | "fun_cases"
            | "fun_cases_unfolding"
            | "hinj"
            | "congr_simp"
            | "enumToBitVec"
            | "eq_iff_enumToBitVec_eq"
            | "enumToBitVec_le"
            | "eq_cond_enumToBitVec"
    ) || numbered("eq_")
        || numbered("hcongr_")
        || numbered("congr_eq_")
        || s.ends_with("_spec")
        || s.contains("_spec_")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(s: &str) -> Name {
        Name::dotted(s)
    }

    #[test]
    fn visibility_follows_the_module_view() {
        let mut index = ModuleDecls::new();
        let a = index.intern(&n("M.A"));
        let b = index.intern(&n("M.B"));
        index.add_const(
            a,
            n("x"),
            DeclFlags {
                protected: true,
                exported: true,
            },
        );
        index.add_const(
            a,
            n("_private.M.A.0.y"),
            DeclFlags {
                protected: false,
                exported: false,
            },
        );
        index.add_const(b, n("z"), DeclFlags::default());
        index.add_alias(a, n("w"), n("x"));
        index.add_alias(b, n("w"), n("z"));
        let index = Arc::new(index);
        let only_a = ImportedDecls::new(index.clone(), &|m| {
            if *m == n("M.A") {
                ModuleView::Exported
            } else {
                ModuleView::Hidden
            }
        });
        assert!(only_a.contains(&n("x")) && only_a.is_protected(&n("x")));
        assert!(!only_a.contains(&n("_private.M.A.0.y")));
        assert!(!only_a.contains(&n("z")));
        assert_eq!(only_a.aliases(&n("w")), vec![n("x")]);
        let all = ImportedDecls::new(index, &|_| ModuleView::All);
        assert!(all.contains(&n("_private.M.A.0.y")) && all.contains(&n("z")));
        // Newest first.
        assert_eq!(all.aliases(&n("w")), vec![n("z"), n("x")]);
    }

    #[test]
    fn own_declarations_join_the_imported_ones() {
        let mut f = FileDecls {
            main_module: n("F"),
            ..FileDecls::default()
        };
        assert!(!f.contains(&n("a.b")));
        f.own.add_const(n("a.b"), true);
        assert!(f.contains(&n("a.b")) && f.is_protected(&n("a.b")));
        f.own.add_alias(n("c"), n("a.b"));
        assert_eq!(f.aliases(&n("c"), false), vec![n("a.b")]);
        assert!(f.aliases(&n("c"), true).is_empty());
        assert_eq!(
            f.private_candidates(&n("q")),
            vec![mk_private_name(&n("F"), &n("q"))]
        );
    }

    #[test]
    fn reserved_candidates() {
        for s in [
            "f.eq_1",
            "f.eq_def",
            "f.induct",
            "C.mk.hinj",
            "f.eq_12",
            "g.map_spec",
        ] {
            assert!(is_reserved_name_candidate(&n(s)), "{s}");
        }
        for s in ["f.eq", "f.eq_x", "f", "Nat.add"] {
            assert!(!is_reserved_name_candidate(&n(s)), "{s}");
        }
    }
}
