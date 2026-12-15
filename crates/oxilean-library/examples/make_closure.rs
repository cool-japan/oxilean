//! Compute the crate's test closure from a library dump: a small dump
//! directory, in the dump's own format, holding the constants a list of names
//! needs, packed into one zstd file (`testdata/init-closure.pack.zst`).
//!
//! ```text
//! make_closure <dump-dir> <names-file> <out-dir> <pack-file> [<const-hash-dir> [<header-probe-dir> <header-name>...]]
//! make_closure --over <base-dump-dir> <base-names-file> <base-header-probe-dir> <base-header,…|->
//!              <dump-dir> <names-file> <out-dir> <pack-file> <header-probe-dir> <header-name>...
//! ```
//!
//! The file names follow the dump's root module (`root-module.txt`, copied).
//!
//! *Two libraries* (`--over`: a layered dump over its base, `Std` over
//! `Init`; `testdata/init-std-closure.pack.zst`). The closure of the layered
//! dump's names is taken in its own export; a constant it uses that its
//! export does not declare is the base's and joins the base's names, and the
//! base's closure is taken as for one library. A constant of the base that
//! has a copy in a module of the layered dump (`constant_copy`: a name the
//! base owns, realized again above it) pulls in what that copy uses, in
//! either library, to a fixed point over both. The layered dump's table rows
//! are kept when their constants are in the union of the two closures. The
//! two reduced dumps are written to `<out-dir>/<base root>` and
//! `<out-dir>/<root>` with their `modules.txt` (whole, in the manifest), the
//! layered one with a `bases.tsv` that pins the reduced base, and packed
//! under those two directory names; the header probes are reduced to the
//! union (the layered dump's) and to the base's closure (the base's).
//!
//! * **Constants.** Starting from the names, a constant pulls in the
//!   constants its type, value and recursor rules use, and a constructor or
//!   recursor its whole inductive record; a quotient primitive pulls in `Eq`
//!   and the four quotient records (`LeanExport`'s `dumpConstant` rule); a
//!   theorem realized in several modules also pulls in what the types and
//!   values of its other modules' copies (`constant_copy`) use.
//! * **Exported level.** The exported export's records of those constants.
//! * **Server level.** The server tables' rows (same filter); the server
//!   space is the closure's exported export continued by its own extra file,
//!   as in the dump: a server reference below the original exported export's
//!   length is a record of that export, one above it a record of the server
//!   extra file.
//! * **Tables.** Every `module` row (so imports resolve); of the other
//!   tables, a row is kept when every constant it names (its constant fields
//!   and the constants inside its expressions) is in the closure.
//! * **Pools.** Exactly what the kept records reach, renumbered densely in the
//!   original order (children before parents).
//! * `MANIFEST.tsv` (the `gzip9_bytes` column is 0: not measured here) and
//!   `logs/dump-*.out` with a `COUNTS` line computed from the closure.
//! * `closure-names.txt` beside them (not packed): the closure's constants.
//! * With `<const-hash-dir>` (the probe's `const-hash/`, written by real Lean:
//!   `libraryprobe hash`), `const-hash/private.tsv`, `const-hash/exported.tsv`
//!   and `const-hash/server.tsv`:
//!   the probe's lines of the closure's constants, packed (not in the
//!   manifest), the reference of the hash gate's test on the closure.
//! * With `<header-probe-dir>` (what `./run.sh probe-headers` wrote from real
//!   Lean) and header names, `headers/<name>.modules.tsv` whole (the closure
//!   keeps every module and its imports) and `headers/<name>.hash.tsv` and
//!   `headers/<name>.excluded.tsv` reduced to the closure's constants: the
//!   reference of the loader gate's test on the closure.
//!
//! The pack is `OXLIBPACK1\n`, then per file `<path>\n<byte length>\n<bytes>`,
//! compressed with `oxiarc-zstd`.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use oxilean_export::records::{DeclRec, ExprRec, LevelRec, NameRec};
use oxilean_export::RecordStore;
use oxilean_kernel::{BinderInfo, DefinitionSafety, Name, QuotKind, ReducibilityHint};
use oxilean_library::cache::module::sha256_hex;
use oxilean_library::dump::{kernel_name_of, DumpDir, DumpLevel, ROOT_MODULE_FILE};
use oxilean_library::layered::{BasePin, BASES_FILE, BASES_HEADER};
use oxilean_library::tables::refs::NameRole;
use oxilean_library::tables::{write_table_dir, TableId, TableSet, TableVisitor};
use oxilean_library::{LibraryError, LibraryResult};
use serde_json::{json, Value};

fn parse_name(text: &str) -> Name {
    let mut n = Name::anonymous();
    for c in text.split('.') {
        n = match c.parse::<u64>() {
            Ok(i) => n.append_num(i),
            Err(_) => n.append_str(c.to_string()),
        };
    }
    n
}

/// The constants an expression uses, over a store, with a shared visited set.
fn used_constants(store: &RecordStore, root: u32, seen: &mut HashSet<u32>, out: &mut Vec<u32>) {
    let mut stack = vec![root];
    while let Some(i) = stack.pop() {
        if !seen.insert(i) {
            continue;
        }
        if let Some(e) = store.exprs.get(i as usize) {
            if let ExprRec::Const { name, .. } = e {
                out.push(*name);
            }
            stack.extend(e.children());
        }
    }
}

fn decl_roots(d: &DeclRec) -> Vec<u32> {
    d.expr_roots()
}

/// The closure of declaration records (indices into `store.decls`). A name
/// the export does not declare is an error, or, with `outside` (a layered
/// dump: the name is a base's), is collected there.
fn closure(
    store: &RecordStore,
    roots: &[Name],
    mut outside: Option<&mut BTreeSet<Name>>,
) -> LibraryResult<(BTreeSet<usize>, HashSet<Name>)> {
    let mut decl_of: HashMap<Name, usize> = HashMap::new();
    let mut quot_decls: Vec<usize> = Vec::new();
    for (k, d) in store.decls.iter().enumerate() {
        if matches!(d, DeclRec::Quot { .. }) {
            quot_decls.push(k);
        }
        for n in d.introduced_names() {
            if let Some(kn) = store.kernel_name(n) {
                decl_of.insert(kn.clone(), k);
            }
        }
    }
    let mut kept: BTreeSet<usize> = BTreeSet::new();
    let mut stack: Vec<Name> = roots.to_vec();
    let mut seen_exprs: HashSet<u32> = HashSet::new();
    let mut quot_done = false;
    while let Some(n) = stack.pop() {
        let Some(&k) = decl_of.get(&n) else {
            match outside.as_deref_mut() {
                Some(o) => {
                    o.insert(n);
                    continue;
                }
                None => {
                    return Err(LibraryError::NotFound(format!(
                        "{n}: not a constant of the export"
                    )))
                }
            }
        };
        if !kept.insert(k) {
            continue;
        }
        let d = &store.decls[k];
        if matches!(d, DeclRec::Quot { .. }) && !quot_done {
            quot_done = true;
            stack.push(parse_name("Eq"));
            for &q in &quot_decls {
                for m in store.decls[q].introduced_names() {
                    if let Some(kn) = store.kernel_name(m) {
                        stack.push(kn.clone());
                    }
                }
            }
        }
        let mut used = Vec::new();
        for r in decl_roots(d) {
            used_constants(store, r, &mut seen_exprs, &mut used);
        }
        for u in used {
            if let Some(kn) = store.kernel_name(u) {
                stack.push(kn.clone());
            }
        }
    }
    let mut names = HashSet::new();
    for &k in &kept {
        for n in store.decls[k].introduced_names() {
            if let Some(kn) = store.kernel_name(n) {
                names.insert(kn.clone());
            }
        }
    }
    Ok((kept, names))
}

/// Decides which table rows to keep (every constant inside the closure),
/// and collects the pool references of the kept rows.
struct RowFilter<'a> {
    store: &'a RecordStore,
    private_store: &'a RecordStore,
    names: &'a HashSet<Name>,
    current: Option<(TableId, usize)>,
    counters: HashMap<TableId, usize>,
    drop: HashSet<(TableId, usize)>,
}

impl RowFilter<'_> {
    fn store_for(&self, table: TableId) -> &RecordStore {
        if table == TableId::Visibility {
            self.private_store
        } else {
            self.store
        }
    }
    fn reject(&mut self) {
        if let Some(c) = self.current {
            self.drop.insert(c);
        }
    }
}

impl TableVisitor for RowFilter<'_> {
    fn record(&mut self, table: TableId, _module: Option<u32>) {
        let c = self.counters.entry(table).or_insert(0);
        self.current = Some((table, *c));
        *c += 1;
    }
    fn name(&mut self, table: TableId, idx: &mut u32, role: NameRole) {
        if role == NameRole::Constant {
            let ok = self
                .store_for(table)
                .kernel_name(*idx)
                .is_some_and(|n| self.names.contains(n));
            if !ok {
                self.reject();
            }
        }
    }
    fn expr(&mut self, table: TableId, idx: &mut u32) {
        let store = self.store_for(table);
        let mut used = Vec::new();
        used_constants(store, *idx, &mut HashSet::new(), &mut used);
        let ok = used.iter().all(|u| {
            store
                .kernel_name(*u)
                .is_some_and(|n| self.names.contains(n))
        });
        if !ok {
            self.reject();
        }
    }
}

fn filter_tables(
    tables: &mut TableSet,
    store: &RecordStore,
    private_store: &RecordStore,
    names: &HashSet<Name>,
) -> BTreeMap<String, (usize, usize)> {
    let before: Vec<(TableId, usize)> = TableId::ALL
        .iter()
        .map(|&t| (t, tables.len_of(t)))
        .collect();
    let mut f = RowFilter {
        store,
        private_store,
        names,
        current: None,
        counters: HashMap::new(),
        drop: HashSet::new(),
    };
    tables.visit_refs(&mut f);
    let drop = f.drop;
    tables.retain_records(&mut |t, i| t == TableId::Module || !drop.contains(&(t, i)));
    before
        .into_iter()
        .map(|(t, n)| (t.stem().to_string(), (n, tables.len_of(t))))
        .collect()
}

/// The pool references a closure keeps, renumbered.
#[derive(Default)]
struct Pools {
    names: BTreeSet<u32>,
    levels: BTreeSet<u32>,
    exprs: BTreeSet<u32>,
}

impl Pools {
    fn add_expr(&mut self, store: &RecordStore, root: u32) {
        let mut stack = vec![root];
        while let Some(i) = stack.pop() {
            if !self.exprs.insert(i) {
                continue;
            }
            let Some(e) = store.exprs.get(i as usize) else {
                continue;
            };
            match e {
                ExprRec::Sort(l) => self.add_level(store, *l),
                ExprRec::Const { name, us } => {
                    self.add_name(store, *name);
                    for u in us.iter() {
                        self.add_level(store, *u);
                    }
                }
                ExprRec::Lam(b) | ExprRec::ForallE(b) => self.add_name(store, b.name),
                ExprRec::LetE { name, .. } => self.add_name(store, *name),
                ExprRec::Proj { type_name, .. } => self.add_name(store, *type_name),
                _ => {}
            }
            stack.extend(e.children());
        }
    }
    fn add_level(&mut self, store: &RecordStore, l: u32) {
        if l == 0 || !self.levels.insert(l) {
            return;
        }
        match store.levels.get(l as usize) {
            Some(LevelRec::Succ(a)) => self.add_level(store, *a),
            Some(LevelRec::Max(a, b) | LevelRec::IMax(a, b)) => {
                self.add_level(store, *a);
                self.add_level(store, *b);
            }
            Some(LevelRec::Param(n)) => self.add_name(store, *n),
            _ => {}
        }
    }
    fn add_name(&mut self, store: &RecordStore, n: u32) {
        let mut n = n;
        while n != 0 && self.names.insert(n) {
            n = match store.names.get(n as usize) {
                Some(NameRec::Str { pre, .. } | NameRec::Num { pre, .. }) => *pre,
                _ => 0,
            };
        }
    }
    fn add_decl(&mut self, store: &RecordStore, d: &DeclRec) {
        for n in d.referenced_names() {
            self.add_name(store, n);
        }
        for r in d.expr_roots() {
            self.add_expr(store, r);
        }
    }
    fn maps(&self) -> (HashMap<u32, u32>, HashMap<u32, u32>, HashMap<u32, u32>) {
        let rank = |s: &BTreeSet<u32>, base: u32| -> HashMap<u32, u32> {
            s.iter()
                .enumerate()
                .map(|(k, &i)| (i, k as u32 + base))
                .collect()
        };
        let mut n = rank(&self.names, 1);
        n.insert(0, 0);
        let mut l = rank(&self.levels, 1);
        l.insert(0, 0);
        (n, l, rank(&self.exprs, 0))
    }
}

/// Collects (and later remaps) the pool references of table rows.
struct RefPass<'a> {
    pools: &'a mut Pools,
    private_pools: Option<&'a mut Pools>,
    store: &'a RecordStore,
    private_store: &'a RecordStore,
}

impl TableVisitor for RefPass<'_> {
    fn record(&mut self, _table: TableId, _module: Option<u32>) {}
    fn name(&mut self, table: TableId, idx: &mut u32, _role: NameRole) {
        if table == TableId::Visibility {
            if let Some(p) = self.private_pools.as_deref_mut() {
                p.add_name(self.private_store, *idx);
            }
        } else {
            self.pools.add_name(self.store, *idx);
        }
    }
    fn expr(&mut self, table: TableId, idx: &mut u32) {
        if table == TableId::Visibility {
            if let Some(p) = self.private_pools.as_deref_mut() {
                p.add_expr(self.private_store, *idx);
            }
        } else {
            self.pools.add_expr(self.store, *idx);
        }
    }
}

struct Remap<'a> {
    n: &'a HashMap<u32, u32>,
    e: &'a HashMap<u32, u32>,
    pn: &'a HashMap<u32, u32>,
    pe: &'a HashMap<u32, u32>,
    missing: u64,
}

impl TableVisitor for Remap<'_> {
    fn record(&mut self, _table: TableId, _module: Option<u32>) {}
    fn name(&mut self, table: TableId, idx: &mut u32, _role: NameRole) {
        let m = if table == TableId::Visibility {
            self.pn
        } else {
            self.n
        };
        match m.get(idx) {
            Some(&v) => *idx = v,
            None => self.missing += 1,
        }
    }
    fn expr(&mut self, table: TableId, idx: &mut u32) {
        let m = if table == TableId::Visibility {
            self.pe
        } else {
            self.e
        };
        match m.get(idx) {
            Some(&v) => *idx = v,
            None => self.missing += 1,
        }
    }
}

fn bi(b: BinderInfo) -> &'static str {
    match b {
        BinderInfo::Default => "default",
        BinderInfo::Implicit => "implicit",
        BinderInfo::StrictImplicit => "strictImplicit",
        BinderInfo::InstImplicit => "instImplicit",
    }
}

fn get(m: &HashMap<u32, u32>, i: u32) -> LibraryResult<u32> {
    m.get(&i)
        .copied()
        .ok_or_else(|| LibraryError::Invalid(format!("index {i} not kept")))
}

fn gets(m: &HashMap<u32, u32>, xs: &[u32]) -> LibraryResult<Vec<u32>> {
    xs.iter().map(|&x| get(m, x)).collect()
}

/// The renumbering of a pool space: original index → closure index.
struct Maps {
    n: HashMap<u32, u32>,
    l: HashMap<u32, u32>,
    e: HashMap<u32, u32>,
}

/// Write the pool records of `pools` (indices of `store`), each reference
/// renumbered by `maps`.
fn write_pool_lines(
    store: &RecordStore,
    pools: &Pools,
    maps: &Maps,
    out: &mut String,
) -> LibraryResult<()> {
    let (nm, lm, em) = (&maps.n, &maps.l, &maps.e);
    let line = |v: Value, out: &mut String| {
        out.push_str(&v.to_string());
        out.push('\n');
    };
    for &i in &pools.names {
        let v = match &store.names[i as usize] {
            NameRec::Str { pre, s } => {
                json!({"in": get(nm, i)?, "str": {"pre": get(nm, *pre)?, "str": s.as_ref()}})
            }
            NameRec::Num { pre, i: k } => {
                json!({"in": get(nm, i)?, "num": {"pre": get(nm, *pre)?, "i": k}})
            }
            NameRec::Anonymous => continue,
        };
        line(v, out);
    }
    for &i in &pools.levels {
        let il = get(lm, i)?;
        let v = match store.levels[i as usize] {
            LevelRec::Succ(a) => json!({"il": il, "succ": get(lm, a)?}),
            LevelRec::Max(a, b) => json!({"il": il, "max": [get(lm, a)?, get(lm, b)?]}),
            LevelRec::IMax(a, b) => json!({"il": il, "imax": [get(lm, a)?, get(lm, b)?]}),
            LevelRec::Param(n) => json!({"il": il, "param": get(nm, n)?}),
            LevelRec::Zero => continue,
        };
        line(v, out);
    }
    for &i in &pools.exprs {
        let ie = get(em, i)?;
        let v = match &store.exprs[i as usize] {
            ExprRec::BVar(k) => json!({"ie": ie, "bvar": k}),
            ExprRec::Sort(l) => json!({"ie": ie, "sort": get(lm, *l)?}),
            ExprRec::Const { name, us } => {
                json!({"ie": ie, "const": {"name": get(nm, *name)?, "us": gets(lm, us)?}})
            }
            ExprRec::App { fun, arg } => {
                json!({"ie": ie, "app": {"fn": get(em, *fun)?, "arg": get(em, *arg)?}})
            }
            ExprRec::Lam(b) => {
                json!({"ie": ie, "lam": {"binderInfo": bi(b.info), "body": get(em, b.body)?, "name": get(nm, b.name)?, "type": get(em, b.ty)?}})
            }
            ExprRec::ForallE(b) => {
                json!({"ie": ie, "forallE": {"binderInfo": bi(b.info), "body": get(em, b.body)?, "name": get(nm, b.name)?, "type": get(em, b.ty)?}})
            }
            ExprRec::LetE {
                name,
                ty,
                value,
                body,
                nondep,
            } => {
                json!({"ie": ie, "letE": {"body": get(em, *body)?, "name": get(nm, *name)?, "nondep": nondep, "type": get(em, *ty)?, "value": get(em, *value)?}})
            }
            ExprRec::NatLit(n) => json!({"ie": ie, "natVal": n.to_string()}),
            ExprRec::StrLit(s) => json!({"ie": ie, "strVal": s.as_ref()}),
            ExprRec::MData { data, expr } => {
                let mut m = serde_json::Map::new();
                for d in data.iter() {
                    m.insert(d.key.to_string(), Value::String(d.value.to_string()));
                }
                json!({"ie": ie, "mdata": {"data": Value::Object(m), "expr": get(em, *expr)?}})
            }
            ExprRec::Proj {
                type_name,
                idx,
                structure,
            } => {
                json!({"ie": ie, "proj": {"idx": idx, "struct": get(em, *structure)?, "typeName": get(nm, *type_name)?}})
            }
        };
        line(v, out);
    }
    Ok(())
}

/// Write the export of a closure (pools, then declaration records) in the
/// `lean4export` 3.1.0 format; returns the line count.
fn write_export(
    store: &RecordStore,
    pools: &Pools,
    decls: &[usize],
    path: &Path,
) -> LibraryResult<(u64, u64, u64)> {
    let (nm, lm, em) = pools.maps();
    let maps = Maps {
        n: nm,
        l: lm,
        e: em,
    };
    let mut out = String::new();
    let meta = json!({"meta": {
        "exporter": {"name": store.meta.exporter_name, "version": store.meta.exporter_version},
        "format": {"version": store.meta.format_version},
        "lean": {"githash": store.meta.lean_githash, "version": store.meta.lean_version}
    }});
    out.push_str(&meta.to_string());
    out.push('\n');
    write_pool_lines(store, pools, &maps, &mut out)?;
    let (nm, em) = (&maps.n, &maps.e);
    let line = |v: Value, out: &mut String| {
        out.push_str(&v.to_string());
        out.push('\n');
    };
    let hints = |h: ReducibilityHint| match h {
        ReducibilityHint::Opaque => json!("opaque"),
        ReducibilityHint::Abbrev => json!("abbrev"),
        ReducibilityHint::Regular(k) => json!({"regular": k}),
    };
    let safety = |s: DefinitionSafety| match s {
        DefinitionSafety::Safe => "safe",
        DefinitionSafety::Unsafe => "unsafe",
        DefinitionSafety::Partial => "partial",
    };
    for &k in decls {
        let v = match &store.decls[k] {
            DeclRec::Axiom { common, is_unsafe } => {
                json!({"axiom": {"isUnsafe": is_unsafe, "levelParams": gets(nm, &common.level_params)?, "name": get(nm, common.name)?, "type": get(em, common.ty)?}})
            }
            DeclRec::Defn(d) => {
                json!({"def": {"all": gets(nm, &d.all)?, "hints": hints(d.hints), "levelParams": gets(nm, &d.common.level_params)?, "name": get(nm, d.common.name)?, "safety": safety(d.safety), "type": get(em, d.common.ty)?, "value": get(em, d.value)?}})
            }
            DeclRec::Thm(d) => {
                json!({"thm": {"all": gets(nm, &d.all)?, "levelParams": gets(nm, &d.common.level_params)?, "name": get(nm, d.common.name)?, "type": get(em, d.common.ty)?, "value": get(em, d.value)?}})
            }
            DeclRec::Opaque(d) => {
                json!({"opaque": {"all": gets(nm, &d.all)?, "isUnsafe": d.is_unsafe, "levelParams": gets(nm, &d.common.level_params)?, "name": get(nm, d.common.name)?, "type": get(em, d.common.ty)?, "value": get(em, d.value)?}})
            }
            DeclRec::Quot { common, kind } => {
                let k = match kind {
                    QuotKind::Type => "type",
                    QuotKind::Mk => "ctor",
                    QuotKind::Lift => "lift",
                    QuotKind::Ind => "ind",
                };
                json!({"quot": {"kind": k, "levelParams": gets(nm, &common.level_params)?, "name": get(nm, common.name)?, "type": get(em, common.ty)?}})
            }
            DeclRec::Inductive(b) => {
                let mut types = Vec::new();
                for t in &b.types {
                    types.push(json!({"all": gets(nm, &t.all)?, "ctors": gets(nm, &t.ctors)?, "isRec": t.is_rec, "isReflexive": t.is_reflexive, "isUnsafe": t.is_unsafe, "levelParams": gets(nm, &t.common.level_params)?, "name": get(nm, t.common.name)?, "numIndices": t.num_indices, "numNested": t.num_nested, "numParams": t.num_params, "type": get(em, t.common.ty)?}));
                }
                let mut ctors = Vec::new();
                for c in &b.ctors {
                    ctors.push(json!({"cidx": c.cidx, "induct": get(nm, c.induct)?, "isUnsafe": c.is_unsafe, "levelParams": gets(nm, &c.common.level_params)?, "name": get(nm, c.common.name)?, "numFields": c.num_fields, "numParams": c.num_params, "type": get(em, c.common.ty)?}));
                }
                let mut recs = Vec::new();
                for r in &b.recs {
                    let mut rules = Vec::new();
                    for x in &r.rules {
                        rules.push(json!({"ctor": get(nm, x.ctor)?, "nfields": x.nfields, "rhs": get(em, x.rhs)?}));
                    }
                    recs.push(json!({"all": gets(nm, &r.all)?, "isUnsafe": r.is_unsafe, "k": r.k, "levelParams": gets(nm, &r.common.level_params)?, "name": get(nm, r.common.name)?, "numIndices": r.num_indices, "numMinors": r.num_minors, "numMotives": r.num_motives, "numParams": r.num_params, "rules": rules, "type": get(em, r.common.ty)?}));
                }
                json!({"inductive": {"ctors": ctors, "recs": recs, "types": types}})
            }
        };
        line(v, &mut out);
    }
    std::fs::write(path, out.as_bytes())
        .map_err(|e| LibraryError::io(&path.display().to_string(), &e))?;
    Ok((
        pools.names.len() as u64 + 1,
        pools.exprs.len() as u64,
        decls.len() as u64,
    ))
}

/// Renumbers the server tables' references: below the original exported
/// export's length through the closure's exported map, above it through the
/// server extra file's map.
struct SplitRemap<'a> {
    shared: &'a Maps,
    extra: &'a Maps,
    bound_names: u32,
    bound_exprs: u32,
    missing: u64,
}

impl TableVisitor for SplitRemap<'_> {
    fn record(&mut self, _table: TableId, _module: Option<u32>) {}
    fn name(&mut self, _table: TableId, idx: &mut u32, _role: NameRole) {
        let m = if *idx < self.bound_names {
            &self.shared.n
        } else {
            &self.extra.n
        };
        match m.get(idx) {
            Some(&v) => *idx = v,
            None => self.missing += 1,
        }
    }
    fn expr(&mut self, _table: TableId, idx: &mut u32) {
        let m = if *idx < self.bound_exprs {
            &self.shared.e
        } else {
            &self.extra.e
        };
        match m.get(idx) {
            Some(&v) => *idx = v,
            None => self.missing += 1,
        }
    }
}

/// Move the indices of `from` below the bounds into `into` (records of the
/// shared export), keeping the rest in `from`.
fn split_shared(from: &mut Pools, into: &mut Pools, bounds: (u32, u32, u32)) {
    let (bn, bl, be) = bounds;
    let high_n = from.names.split_off(&bn);
    into.names.append(&mut from.names);
    from.names = high_n;
    let high_l = from.levels.split_off(&bl);
    into.levels.append(&mut from.levels);
    from.levels = high_l;
    let high_e = from.exprs.split_off(&be);
    into.exprs.append(&mut from.exprs);
    from.exprs = high_e;
}

/// The maps of the server extra file: its records numbered after the
/// closure's exported export, the shared records through `shared`.
fn extra_maps(extra: &Pools, shared: &Maps) -> Maps {
    let next = |m: &HashMap<u32, u32>| m.values().copied().max().map_or(0, |x| x + 1);
    let (n0, l0, e0) = (next(&shared.n), next(&shared.l), next(&shared.e));
    let mut n = shared.n.clone();
    let mut l = shared.l.clone();
    let mut e = shared.e.clone();
    for (k, &i) in extra.names.iter().enumerate() {
        n.insert(i, n0 + k as u32);
    }
    for (k, &i) in extra.levels.iter().enumerate() {
        l.insert(i, l0 + k as u32);
    }
    for (k, &i) in extra.exprs.iter().enumerate() {
        e.insert(i, e0 + k as u32);
    }
    Maps { n, l, e }
}

/// A dump read for a closure: its three spaces and tables.
struct Source {
    dump: DumpDir,
    pstore: RecordStore,
    estore: RecordStore,
    sstore: RecordStore,
    /// Where the server space's extra records begin (names, levels,
    /// expressions of the exported export alone).
    bounds: (u32, u32, u32),
    ptables: TableSet,
    etables: TableSet,
    stables: TableSet,
}

fn read_source(dir: &str) -> LibraryResult<Source> {
    let dump = DumpDir::open(PathBuf::from(dir))?;
    let pstore = dump.read_space(DumpLevel::Private)?;
    let estore = dump.read_space(DumpLevel::Exported)?;
    let sstore = dump.read_space(DumpLevel::Server)?;
    // the original exported export alone: where the server space's extra
    // records begin
    let export_only = {
        let p = dump.export_path(DumpLevel::Exported);
        let f =
            std::fs::File::open(&p).map_err(|e| LibraryError::io(&p.display().to_string(), &e))?;
        oxilean_export::read_records(std::io::BufReader::new(f))
            .map_err(|e| LibraryError::Export(e.to_string()))?
            .0
    };
    let to_u32 = |n: usize| u32::try_from(n).map_err(|_| LibraryError::Invalid("pool size".into()));
    let bounds = (
        to_u32(export_only.names.len())?,
        to_u32(export_only.levels.len())?,
        to_u32(export_only.exprs.len())?,
    );
    drop(export_only);
    let ptables = dump.read_tables(DumpLevel::Private)?;
    let etables = dump.read_tables(DumpLevel::Exported)?;
    let stables = dump.read_tables(DumpLevel::Server)?;
    Ok(Source {
        dump,
        pstore,
        estore,
        sstore,
        bounds,
        ptables,
        etables,
        stables,
    })
}

fn read_names(file: &str) -> LibraryResult<Vec<Name>> {
    let text = std::fs::read_to_string(file).map_err(|e| LibraryError::io(file, &e))?;
    Ok(text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(parse_name)
        .collect())
}

/// The closure of `roots` in a dump's private export, to a fixed point with
/// the copies: a constant's copies in other modules (`constant_copy`, a
/// theorem realized in several modules) are part of it, so the constants
/// their types and values use join the closure. `known` are constants of
/// another library's closure whose copies in this dump count as well (a
/// name a base owns); `outside` collects the names this dump's export does
/// not declare (see [`closure`]). `roots` grows by what the copies added.
fn close(
    src: &Source,
    roots: &mut Vec<Name>,
    known: &HashSet<Name>,
    mut outside: Option<&mut BTreeSet<Name>>,
) -> LibraryResult<(BTreeSet<usize>, HashSet<Name>)> {
    let pstore = &src.pstore;
    let mut in_roots: HashSet<Name> = roots.iter().cloned().collect();
    loop {
        let (pdecls, names) = closure(pstore, roots, outside.as_deref_mut())?;
        let mut used = Vec::new();
        let mut seen = HashSet::new();
        for row in &src.ptables.constant_copy {
            if pstore
                .kernel_name(row.name.0)
                .is_some_and(|n| names.contains(n) || known.contains(n))
            {
                used_constants(pstore, row.ty.0, &mut seen, &mut used);
                if let Some(v) = row.value {
                    used_constants(pstore, v.0, &mut seen, &mut used);
                }
            }
        }
        let extra: Vec<Name> = used
            .into_iter()
            .filter_map(|n| pstore.kernel_name(n).cloned())
            .filter(|n| !names.contains(n) && !in_roots.contains(n))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        if extra.is_empty() {
            return Ok((pdecls, names));
        }
        in_roots.extend(extra.iter().cloned());
        roots.extend(extra);
    }
}

/// What a closure's directory gets beside the dump's own files.
struct Extras<'a> {
    /// The probe's `const-hash/` directory.
    hash_dir: Option<&'a Path>,
    /// The header probes' directory and the headers to reduce.
    header_dir: Option<&'a Path>,
    header_names: &'a [String],
    /// One of two libraries: `modules.txt` is written and listed.
    layered: bool,
    /// The pin of the base (a dump over a base): the row of `bases.tsv`, and
    /// the base's module count for the `COUNTS` lines.
    base: Option<&'a BasePin>,
}

/// Write the closure of one dump into `out`: `pdecls` its declaration
/// records, `names` its constants, `others` the constants of the other
/// library's closure (table rows may name them). Returns the files to pack,
/// relative to `out`.
fn emit(
    src: Source,
    roots: usize,
    pdecls: &BTreeSet<usize>,
    names: &HashSet<Name>,
    others: &HashSet<Name>,
    out: &Path,
    extras: &Extras<'_>,
) -> LibraryResult<Vec<String>> {
    let Source {
        dump,
        pstore,
        estore,
        sstore,
        bounds,
        mut ptables,
        mut etables,
        mut stables,
    } = src;
    let hash_dir = extras.hash_dir;
    let header_dir = extras.header_dir;
    let header_names = extras.header_names;
    // what a table row may name, and what a probe line is kept for
    let wanted_names: HashSet<Name> = names.union(others).cloned().collect();
    println!(
        "closure: {} names -> {} declaration records, {} constants",
        roots,
        pdecls.len(),
        names.len()
    );
    let mut sorted: Vec<String> = names.iter().map(ToString::to_string).collect();
    sorted.sort();
    std::fs::create_dir_all(out).map_err(|e| LibraryError::io(&out.display().to_string(), &e))?;
    std::fs::write(out.join("closure-names.txt"), sorted.join("\n") + "\n")
        .map_err(|e| LibraryError::io("closure-names.txt", &e))?;
    let edecls: Vec<usize> = estore
        .decls
        .iter()
        .enumerate()
        .filter(|(_, d)| {
            d.introduced_names()
                .into_iter()
                .any(|n| estore.kernel_name(n).is_some_and(|k| names.contains(k)))
        })
        .map(|(k, _)| k)
        .collect();
    let pkept = filter_tables(&mut ptables, &pstore, &pstore, &wanted_names);
    let ekept = filter_tables(&mut etables, &estore, &pstore, &wanted_names);
    let skept = filter_tables(&mut stables, &sstore, &pstore, &wanted_names);
    let mut ppools = Pools::default();
    let mut epools = Pools::default();
    let mut spools = Pools::default();
    for &k in pdecls {
        ppools.add_decl(&pstore, &pstore.decls[k]);
    }
    for &k in &edecls {
        epools.add_decl(&estore, &estore.decls[k]);
    }
    ptables.visit_refs(&mut RefPass {
        pools: &mut ppools,
        private_pools: None,
        store: &pstore,
        private_store: &pstore,
    });
    etables.visit_refs(&mut RefPass {
        pools: &mut epools,
        private_pools: Some(&mut ppools),
        store: &estore,
        private_store: &pstore,
    });
    stables.visit_refs(&mut RefPass {
        pools: &mut spools,
        private_pools: None,
        store: &sstore,
        private_store: &pstore,
    });
    // the server references into the shared export join the exported pools
    // (the same records in both spaces); `epools` holds no index of the
    // exported extra file that a server index could be confused with: the
    // two spaces are kept apart by `bounds`
    split_shared(&mut spools, &mut epools, bounds);
    let (pn, pl, pe) = ppools.maps();
    let (en, el, ee) = epools.maps();
    let pmaps = Maps {
        n: pn,
        l: pl,
        e: pe,
    };
    let emaps = Maps {
        n: en,
        l: el,
        e: ee,
    };
    let smaps = extra_maps(&spools, &emaps);
    let mut r = Remap {
        n: &pmaps.n,
        e: &pmaps.e,
        pn: &pmaps.n,
        pe: &pmaps.e,
        missing: 0,
    };
    ptables.visit_refs(&mut r);
    let mut r2 = Remap {
        n: &emaps.n,
        e: &emaps.e,
        pn: &pmaps.n,
        pe: &pmaps.e,
        missing: r.missing,
    };
    etables.visit_refs(&mut r2);
    let mut r3 = SplitRemap {
        shared: &emaps,
        extra: &smaps,
        bound_names: bounds.0,
        bound_exprs: bounds.2,
        missing: r2.missing,
    };
    stables.visit_refs(&mut r3);
    if r3.missing > 0 {
        return Err(LibraryError::Invalid(format!(
            "{} table references not kept",
            r3.missing
        )));
    }
    std::fs::create_dir_all(out.join("logs")).map_err(|e| LibraryError::io("logs", &e))?;
    std::fs::copy(
        dump.root().join(ROOT_MODULE_FILE),
        out.join(ROOT_MODULE_FILE),
    )
    .map_err(|e| LibraryError::io(ROOT_MODULE_FILE, &e))?;
    let pdecl_list: Vec<usize> = pdecls.iter().copied().collect();
    let (p_names, p_exprs, p_decls) = write_export(
        &pstore,
        &ppools,
        &pdecl_list,
        &out.join(dump.export_file_name(DumpLevel::Private)),
    )?;
    let (e_names, e_exprs, e_decls) = write_export(
        &estore,
        &epools,
        &edecls,
        &out.join(dump.export_file_name(DumpLevel::Exported)),
    )?;
    for lvl in [DumpLevel::Private, DumpLevel::Exported] {
        let f = dump.extra_file_name(lvl);
        std::fs::write(out.join(&f), b"").map_err(|e| LibraryError::io(&f, &e))?;
    }
    let mut sextra = String::new();
    write_pool_lines(&sstore, &spools, &smaps, &mut sextra)?;
    let sfile = dump.extra_file_name(DumpLevel::Server);
    std::fs::write(out.join(&sfile), sextra.as_bytes())
        .map_err(|e| LibraryError::io(&sfile, &e))?;
    let s_names = e_names + spools.names.len() as u64;
    let s_exprs = e_exprs + spools.exprs.len() as u64;
    write_table_dir(&ptables, &out.join("tables.private"), false)?;
    write_table_dir(&etables, &out.join("tables.exported"), true)?;
    write_table_dir(&stables, &out.join("tables.server"), false)?;
    let econsts: usize = edecls
        .iter()
        .map(|&k| estore.decls[k].introduced_names().len())
        .sum();
    let root = dump.root_module().to_string();
    // as the dump prints it (`tools/lean-library-dump/LD/Run.lean`, the `COUNTS` line): over
    // a base, `modules` counts the base's modules too and `base_modules` follows it
    let (modules, base_modules) = match extras.base {
        Some(pin) => (
            pin.modules + ptables.module.len() as u64,
            format!("\tbase_modules={}", pin.modules),
        ),
        None => (ptables.module.len() as u64, String::new()),
    };
    let counts = |lvl: &str, listed: usize, rows: usize, nn: u64, ne: u64, nt: usize| {
        format!(
            "COUNTS\tlevel={lvl}\troot={root}\tmodules={modules}{base_modules}\tlisted={listed}\tconstant_rows={rows}\tnames={nn}\texprs={ne}\ttables={nt}\n"
        )
    };
    let n_private_tables = TableId::ALL.iter().filter(|t| !t.exported_only()).count();
    let logs = [
        (
            "logs/dump-private.out",
            counts(
                "private",
                names.len(),
                ptables.constant.len(),
                p_names,
                p_exprs,
                n_private_tables,
            ),
        ),
        (
            "logs/dump-exported.out",
            counts(
                "exported",
                econsts,
                etables.constant.len(),
                e_names,
                e_exprs,
                TableId::ALL.len(),
            ),
        ),
        (
            "logs/dump-server.out",
            counts(
                "server",
                econsts,
                stables.constant.len(),
                s_names,
                s_exprs,
                n_private_tables,
            ),
        ),
    ];
    for (f, text) in &logs {
        std::fs::write(out.join(f), text.as_bytes()).map_err(|e| LibraryError::io(f, &e))?;
    }
    // Manifest and pack.
    let mut files: Vec<String> = vec![
        dump.export_file_name(DumpLevel::Private),
        dump.extra_file_name(DumpLevel::Private),
        dump.export_file_name(DumpLevel::Exported),
        dump.extra_file_name(DumpLevel::Exported),
        dump.extra_file_name(DumpLevel::Server),
        ROOT_MODULE_FILE.to_string(),
    ];
    if extras.layered {
        // one of two libraries: the module list (whole: the closure keeps
        // every module) is what the layered dump's `bases.tsv` pins
        let name = "modules.txt";
        std::fs::copy(dump.root().join(name), out.join(name))
            .map_err(|e| LibraryError::io(name, &e))?;
        files.push(name.to_string());
    }
    if let Some(pin) = extras.base {
        let line = pin.line();
        std::fs::write(out.join(BASES_FILE), format!("{BASES_HEADER}\n{line}\n"))
            .map_err(|e| LibraryError::io(BASES_FILE, &e))?;
        files.push(BASES_FILE.to_string());
    }
    for &t in TableId::ALL {
        if !t.exported_only() {
            files.push(format!("tables.private/{}", t.file_name()));
            files.push(format!("tables.server/{}", t.file_name()));
        }
        files.push(format!("tables.exported/{}", t.file_name()));
    }
    files.sort();
    let mut manifest = String::from("path\tsha256\tlines\tbytes\tgzip9_bytes\n");
    for f in &files {
        let bytes = std::fs::read(out.join(f)).map_err(|e| LibraryError::io(f, &e))?;
        let lines = bytes.iter().filter(|&&b| b == b'\n').count();
        manifest.push_str(&format!(
            "{f}\t{}\t{lines}\t{}\t0\n",
            sha256_hex(&bytes),
            bytes.len()
        ));
    }
    std::fs::write(out.join("MANIFEST.tsv"), manifest.as_bytes())
        .map_err(|e| LibraryError::io("MANIFEST.tsv", &e))?;
    let mut all = files.clone();
    all.push("MANIFEST.tsv".to_string());
    all.extend(logs.iter().map(|(f, _)| (*f).to_string()));
    if let Some(hd) = &hash_dir {
        let wanted: HashSet<u64> = wanted_names
            .iter()
            .map(oxilean_library::hash::name_hash)
            .collect();
        std::fs::create_dir_all(out.join("const-hash"))
            .map_err(|e| LibraryError::io("const-hash", &e))?;
        for lvl in DumpLevel::ALL {
            let src = hd.join(format!("{}.tsv", lvl.label()));
            let text = std::fs::read_to_string(&src)
                .map_err(|e| LibraryError::io(&src.display().to_string(), &e))?;
            let mut kept = String::new();
            for line in text.lines() {
                let h = line
                    .split('\t')
                    .next()
                    .and_then(|x| u64::from_str_radix(x, 16).ok())
                    .ok_or_else(|| LibraryError::Invalid(format!("{}: {line}", src.display())))?;
                if wanted.contains(&h) {
                    kept.push_str(line);
                    kept.push('\n');
                }
            }
            let rel = format!("const-hash/{}.tsv", lvl.label());
            std::fs::write(out.join(&rel), kept.as_bytes())
                .map_err(|e| LibraryError::io(&rel, &e))?;
            println!("const-hash {}: {} lines", lvl.label(), kept.lines().count());
            all.push(rel);
        }
    }
    if let Some(hd) = &header_dir {
        let wanted: HashSet<u64> = wanted_names
            .iter()
            .map(oxilean_library::hash::name_hash)
            .collect();
        std::fs::create_dir_all(out.join("headers"))
            .map_err(|e| LibraryError::io("headers", &e))?;
        for name in header_names {
            for (ext, filter) in [
                ("modules.tsv", false),
                ("hash.tsv", true),
                ("excluded.tsv", true),
            ] {
                let src = hd.join(format!("{name}.{ext}"));
                let text = std::fs::read_to_string(&src)
                    .map_err(|e| LibraryError::io(&src.display().to_string(), &e))?;
                let mut kept = String::new();
                for line in text.lines() {
                    let keep = !filter
                        || line
                            .split('\t')
                            .next()
                            .and_then(|x| u64::from_str_radix(x, 16).ok())
                            .is_some_and(|h| wanted.contains(&h));
                    if keep {
                        kept.push_str(line);
                        kept.push('\n');
                    }
                }
                let rel = format!("headers/{name}.{ext}");
                std::fs::write(out.join(&rel), kept.as_bytes())
                    .map_err(|e| LibraryError::io(&rel, &e))?;
                println!("{rel}: {} lines", kept.lines().count());
                all.push(rel);
            }
        }
    }
    println!(
        "private: {} records, {} names, {} exprs; exported: {} records ({} constants), {} names, {} exprs; server extra: {} names, {} exprs",
        p_decls, p_names, p_exprs, e_decls, econsts, e_names, e_exprs, spools.names.len(), spools.exprs.len()
    );
    for (lvl, kept) in [
        ("private", &pkept),
        ("exported", &ekept),
        ("server", &skept),
    ] {
        for (t, (before, after)) in kept.iter() {
            if before != after {
                println!("  {lvl} {t}: {after} of {before} rows kept");
            }
        }
    }
    Ok(all)
}

/// Write the pack: `OXLIBPACK1`, then every file as path, length, bytes.
fn write_pack(pack: &str, entries: &[(String, PathBuf)]) -> LibraryResult<()> {
    let mut raw: Vec<u8> = b"OXLIBPACK1\n".to_vec();
    for (name, file) in entries {
        let bytes = std::fs::read(file).map_err(|e| LibraryError::io(name, &e))?;
        raw.extend_from_slice(format!("{name}\n{}\n", bytes.len()).as_bytes());
        raw.extend_from_slice(&bytes);
    }
    let z = oxiarc_zstd::compress_with_level(&raw, 19)
        .map_err(|e| LibraryError::Invalid(format!("zstd: {e}")))?;
    std::fs::write(pack, &z).map_err(|e| LibraryError::io(pack, &e))?;
    println!("pack: {} bytes raw, {} bytes zstd", raw.len(), z.len());
    Ok(())
}

/// `--over`: the closures of a layered dump and of its base, as one pack.
fn run_over(args: &[String]) -> LibraryResult<()> {
    let [bd, bn, bhd, bh, d, n, o, p, hd, header_names @ ..] = args else {
        return Err(LibraryError::Invalid(
            "usage: make_closure --over <base-dump-dir> <base-names-file> <base-header-probe-dir> \
             <base-header,…|-> <dump-dir> <names-file> <out-dir> <pack-file> <header-probe-dir> \
             <header-name>..."
                .into(),
        ));
    };
    let base_headers: Vec<String> = bh
        .split(',')
        .filter(|h| !h.is_empty() && *h != "-")
        .map(str::to_string)
        .collect();
    let base = read_source(bd)?;
    let top = read_source(d)?;
    let mut base_roots = read_names(bn)?;
    let mut top_roots = read_names(n)?;
    let (base_seeds, top_seeds) = (base_roots.len(), top_roots.len());
    let mut bnames: HashSet<Name> = HashSet::new();
    let (tdecls, tnames, bdecls, bnames) = loop {
        let mut outside = BTreeSet::new();
        let (td, tn) = close(&top, &mut top_roots, &bnames, Some(&mut outside))?;
        // what the layered dump uses and does not declare is the base's
        for n in outside {
            if !base_roots.contains(&n) {
                base_roots.push(n);
            }
        }
        let (bd, bn) = close(&base, &mut base_roots, &HashSet::new(), None)?;
        if bn.len() == bnames.len() {
            break (td, tn, bd, bn);
        }
        bnames = bn;
    };
    println!(
        "two libraries: {top_seeds} seeds above ({} constants), {base_seeds} seeds below, {} \
         names of the base reached ({} constants)",
        tnames.len(),
        base_roots.len(),
        bnames.len()
    );
    let out = PathBuf::from(o);
    let dir_of = |s: &Source| kernel_name_of(s.dump.root_components()).to_string();
    let (base_dir, top_dir) = (dir_of(&base), dir_of(&top));
    let base_out = out.join(&base_dir);
    let top_out = out.join(&top_dir);
    let base_files = emit(
        base,
        base_roots.len(),
        &bdecls,
        &bnames,
        &HashSet::new(),
        &base_out,
        &Extras {
            hash_dir: None,
            header_dir: Some(Path::new(bhd)),
            header_names: &base_headers,
            layered: true,
            base: None,
        },
    )?;
    let pin = BasePin::of(&base_out)?;
    let top_files = emit(
        top,
        top_roots.len(),
        &tdecls,
        &tnames,
        &bnames,
        &top_out,
        &Extras {
            hash_dir: None,
            header_dir: Some(Path::new(hd)),
            header_names,
            layered: true,
            base: Some(&pin),
        },
    )?;
    let mut entries: Vec<(String, PathBuf)> = Vec::new();
    for f in base_files {
        entries.push((format!("{base_dir}/{f}"), base_out.join(&f)));
    }
    for f in top_files {
        entries.push((format!("{top_dir}/{f}"), top_out.join(&f)));
    }
    write_pack(p, &entries)
}

fn run(args: &[String]) -> LibraryResult<()> {
    if let Some((flag, rest)) = args.split_first() {
        if flag == "--over" {
            return run_over(rest);
        }
    }
    let usage = || {
        LibraryError::Invalid(
            "usage: make_closure <dump-dir> <names-file> <out-dir> <pack-file> \
             [<const-hash-dir> [<header-probe-dir> <header-name>...]]"
                .into(),
        )
    };
    let (dump, names_file, out, pack, hash_dir, header_dir, header_names) = match args {
        [d, n, o, p] => (d, n, o, p, None, None, &[][..]),
        [d, n, o, p, h] => (d, n, o, p, Some(PathBuf::from(h)), None, &[][..]),
        [d, n, o, p, h, hd, rest @ ..] if !rest.is_empty() => (
            d,
            n,
            o,
            p,
            Some(PathBuf::from(h)),
            Some(PathBuf::from(hd)),
            rest,
        ),
        _ => return Err(usage()),
    };
    let src = read_source(dump)?;
    let out = PathBuf::from(out);
    let mut roots = read_names(names_file)?;
    let (pdecls, names) = close(&src, &mut roots, &HashSet::new(), None)?;
    let files = emit(
        src,
        roots.len(),
        &pdecls,
        &names,
        &HashSet::new(),
        &out,
        &Extras {
            hash_dir: hash_dir.as_deref(),
            header_dir: header_dir.as_deref(),
            header_names,
            layered: false,
            base: None,
        },
    )?;
    let entries: Vec<(String, PathBuf)> = files
        .into_iter()
        .map(|f| {
            let path = out.join(&f);
            (f, path)
        })
        .collect();
    write_pack(pack, &entries)
}

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            std::process::ExitCode::from(2)
        }
    }
}
