//! The export writer: declarations of a [`RecordStore`] written back as
//! lean4export NDJSON, format 3.1.0.
//!
//! The writer follows LeanExport's own writer (`LeanExport/Basic.lean` of the
//! pinned toolchain), so that its output is the file LeanExport would write
//! for the same declarations:
//!
//! * `dumpConstant` — a declaration's dependencies (the constants its
//!   expressions use, when they are among the declarations being written and
//!   not written yet) come first; a constructor or recursor stands for its
//!   inductive record; any quotient record writes all four, in the order
//!   `Quot`, `Quot.mk`, `Quot.lift`, `Quot.ind`.
//! * the fields of each record in LeanExport's order — name, universe
//!   parameters (names, then a `Level.param` record for each, as
//!   `dumpUparams` does), type, value, `all`, … — each name, level and
//!   expression written once, children first (`getIdx`), with indices given
//!   in order of first appearance.
//! * `dumpNatDeps` / `dumpStrDeps` — the first `natVal` writes `Nat`, and the
//!   first `strVal` writes `Char.ofNat` and `String.ofList`, before the
//!   literal itself, when they are among the declarations being written.
//! * `Json.compress` — keys in sorted order, no spaces, strings escaped as
//!   Lean's `Json.escape` does (`Lean/Data/Json/Printer.lean`).
//!
//! In the default mode an expression record is written once per *record* of
//! the store, so the store's sharing (which, for a LeanExport file, is
//! LeanExport's sharing up to `Expr.eqv`) is kept, and `mdata` and `nondep`
//! are written as they are. Writing every declaration of a LeanExport file in
//! file order reproduces that file.
//!
//! [`WriteOptions::exact`] shares expression records by what Lean's
//! `Expr.equal` distinguishes (binder names, binder infos, `mdata` data and
//! `nondep` included): two records that would be written with the same text
//! are written once. This is how the library dump (`tools/lean-library-dump`)
//! shares its exports, so a store built from any source — another file, or
//! [`crate::KernelRecords`] in its exact mode — is written as the dump writes
//! it. On a store read from such a file the default mode and the exact mode
//! write the same bytes.
//!
//! [`WriteOptions::strip_mdata`] writes what LeanExport writes without
//! `--export-mdata` (`removeMData`): `mdata` erased, `nondep` set to `false`,
//! and expressions shared up to alpha equivalence (`Expr.eqv`: binder names
//! and binder infos ignored, the first one written wins), which is what
//! external checkers such as `nanoda_bin` expect.

use std::collections::HashMap;
use std::io::{self, Write};

use oxilean_kernel::{BigNat, BinderInfo, DefinitionSafety, Name, QuotKind, ReducibilityHint};

use crate::header::{EXPORTER_NAME, EXPORTER_VERSION, NDJSON_FORMAT_VERSION};
use crate::records::{
    ConstRec, DeclRec, ExprIdx, ExprRec, LevelIdx, LevelRec, NameIdx, NameRec, RecordStore,
};

/// Options of [`write_export`].
#[derive(Debug, Clone, Copy, Default)]
pub struct WriteOptions {
    /// Write as LeanExport does without `--export-mdata`: `mdata` erased,
    /// `nondep := false`, expressions shared up to alpha equivalence.
    pub strip_mdata: bool,
    /// Share expression records by their written text (what `Expr.equal`
    /// distinguishes) instead of by the store's records. Ignored with
    /// `strip_mdata`, which shares up to alpha equivalence.
    pub exact: bool,
}

/// What [`write_export`] wrote.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WriteStats {
    /// Name records.
    pub names: usize,
    /// Level records.
    pub levels: usize,
    /// Expression records.
    pub exprs: usize,
    /// Declaration records (an inductive record counts once).
    pub decl_records: usize,
    /// Declarations of the store written (each `def`/`thm`/`opaque` member,
    /// axiom, quotient and inductive record).
    pub decls: usize,
}

const UNSET: u32 = u32::MAX;

/// Renders one record line, given its written index.
type RenderFn<'s> = Box<dyn Fn(&mut String, u32) + 's>;

/// A level record keyed by its written children (LeanExport shares levels by
/// structural equality).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum LevelKey {
    Succ(u32),
    Max(u32, u32),
    IMax(u32, u32),
    Param(u32),
}

/// An expression keyed up to alpha equivalence by its written children
/// (`Expr.eqv`: binder names and binder infos ignored), for the strip mode.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum AlphaKey {
    BVar(u32),
    Sort(u32),
    Const(u32, Box<[u32]>),
    App(u32, u32),
    Lam(u32, u32),
    Pi(u32, u32),
    Let(u32, u32, u32),
    Nat(Box<BigNat>),
    Str(Box<str>),
    Proj(u32, u32, u32),
}

/// The alpha-equivalence class of every expression of `store` (`Expr.eqv`
/// after `removeMData`: binder names, binder infos, `mdata` and `nondep`
/// ignored; names and levels by store index, which a LeanExport file and
/// [`crate::KernelRecords`] share structurally). Classes are numbered in
/// order of first appearance.
fn alpha_classes(store: &RecordStore) -> io::Result<Vec<u32>> {
    let mut classes: Vec<u32> = Vec::with_capacity(store.exprs.len());
    let mut keys: HashMap<AlphaKey, u32> = HashMap::new();
    for (i, rec) in store.exprs.iter().enumerate() {
        let child = |c: ExprIdx| -> io::Result<u32> {
            classes
                .get(c as usize)
                .copied()
                .filter(|_| (c as usize) < i)
                .ok_or_else(|| {
                    bad(format!(
                        "expression {i} refers to {c}, not an earlier record"
                    ))
                })
        };
        let key = match rec {
            ExprRec::MData { expr, .. } => {
                let c = child(*expr)?;
                classes.push(c);
                continue;
            }
            ExprRec::BVar(n) => AlphaKey::BVar(*n),
            ExprRec::Sort(l) => AlphaKey::Sort(*l),
            ExprRec::Const { name, us } => AlphaKey::Const(*name, us.clone()),
            ExprRec::App { fun, arg } => AlphaKey::App(child(*fun)?, child(*arg)?),
            ExprRec::Lam(b) => AlphaKey::Lam(child(b.ty)?, child(b.body)?),
            ExprRec::ForallE(b) => AlphaKey::Pi(child(b.ty)?, child(b.body)?),
            ExprRec::LetE {
                ty, value, body, ..
            } => AlphaKey::Let(child(*ty)?, child(*value)?, child(*body)?),
            ExprRec::NatLit(v) => AlphaKey::Nat(v.clone()),
            ExprRec::StrLit(s) => AlphaKey::Str(s.clone()),
            ExprRec::Proj {
                type_name,
                idx,
                structure,
            } => AlphaKey::Proj(*type_name, *idx, child(*structure)?),
        };
        let next = u32::try_from(keys.len())
            .map_err(|_| bad("too many expression classes".to_string()))?;
        let c = *keys.entry(key).or_insert(next);
        classes.push(c);
    }
    Ok(classes)
}

/// Write the declarations `selection` (indices into [`RecordStore::decls`],
/// in the order given) of `store` as a lean4export NDJSON file to `out`,
/// header first (the store's Lean version and githash; exporter and format
/// `3.1.0`).
///
/// Only the selected declarations are written: a dependency outside the
/// selection is not pulled in. Pass a buffered writer.
///
/// # Errors
/// An I/O error of `out`, or [`io::ErrorKind::InvalidData`] for a store whose
/// references are out of range or that holds an expression record of a kind
/// the format cannot write.
pub fn write_export<W: Write>(
    store: &RecordStore,
    selection: &[usize],
    options: WriteOptions,
    out: W,
) -> io::Result<WriteStats> {
    let mut w = Writer::new(store, selection, options, out)?;
    w.header()?;
    for &d in selection {
        w.emit_constant(d)?;
    }
    w.out.flush()?;
    Ok(w.stats)
}

/// The order in which LeanExport *started* the declarations of a file it
/// wrote, reconstructed from the file: pass it as the selection of
/// [`write_export`] to write the file again byte for byte.
///
/// LeanExport writes each top-level constant with `dumpConstant`, which
/// writes the constant's dependencies, then its own records. File order is
/// the order in which declaration records were *finished*, and it differs
/// from the order in which they were started in one case: the first `natVal`
/// or `strVal` LeanExport meets writes `Nat`, or `Char.ofNat` and
/// `String.ofList` (with all of their dependencies not yet written), from the
/// middle of the expression of the declaration being written
/// (`dumpNatDeps` / `dumpStrDeps`). Such a declaration `X` has records
/// written before the declaration records of that nested group.
///
/// A declaration's start is the earliest file position of a name or
/// expression record that no earlier declaration record (in file order)
/// reaches, measured in *declaration intervals* (records written before
/// declaration record `j` and after `j - 1` are in interval `j`, from
/// [`RecordStore::decl_mark`]). Declarations are ordered by start; a
/// declaration started inside an interval comes before the declaration that
/// interval ends with, and of two started in the same interval the later
/// finished (the outer one) first. A store without marks keeps file order.
#[must_use]
pub fn leanexport_order(store: &RecordStore) -> Vec<usize> {
    let n = store.decls.len();
    let mut marks = Vec::with_capacity(n);
    for k in 0..n {
        match store.decl_mark(k) {
            Some(m) => marks.push(m),
            None => return (0..n).collect(),
        }
    }
    let interval_of_expr = |e: u32| marks.partition_point(|m| m.1 <= e);
    let interval_of_name = |x: u32| marks.partition_point(|m| m.0 <= x);
    let mut seen_expr = vec![false; store.exprs.len()];
    let mut seen_name = vec![false; store.names.len()];
    let mut keyed: Vec<(usize, std::cmp::Reverse<usize>)> = Vec::with_capacity(n);
    for (k, rec) in store.decls.iter().enumerate() {
        let mut key = k;
        // A name and its prefixes (a prefix written for a longer name is
        // reached only through it).
        let mut note_name = |x: u32, key: &mut usize| {
            let mut cur = x;
            while cur != 0 {
                match seen_name.get_mut(cur as usize) {
                    Some(slot) if !*slot => *slot = true,
                    _ => break,
                }
                *key = (*key).min(interval_of_name(cur));
                cur = match store.names.get(cur as usize) {
                    Some(NameRec::Str { pre, .. } | NameRec::Num { pre, .. }) => *pre,
                    _ => 0,
                };
            }
        };
        for x in rec.referenced_names() {
            note_name(x, &mut key);
        }
        let mut stack = rec.expr_roots();
        while let Some(e) = stack.pop() {
            match seen_expr.get_mut(e as usize) {
                Some(slot) if !*slot => *slot = true,
                _ => continue,
            }
            key = key.min(interval_of_expr(e));
            let Some(er) = store.exprs.get(e as usize) else {
                continue;
            };
            match er {
                ExprRec::Const { name, .. } => note_name(*name, &mut key),
                ExprRec::Lam(b) | ExprRec::ForallE(b) => note_name(b.name, &mut key),
                ExprRec::LetE { name, .. } => note_name(*name, &mut key),
                ExprRec::Proj { type_name, .. } => note_name(*type_name, &mut key),
                _ => {}
            }
            stack.extend(er.children());
        }
        keyed.push((key, std::cmp::Reverse(k)));
    }
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by_key(|&k| keyed[k]);
    order
}

fn bad(msg: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg.into())
}

struct Writer<'s, W: Write> {
    store: &'s RecordStore,
    options: WriteOptions,
    out: W,
    line: String,
    stats: WriteStats,
    name_map: Vec<u32>,
    next_name: u32,
    level_keys: HashMap<LevelKey, u32>,
    level_map: Vec<u32>,
    next_level: u32,
    expr_map: Vec<u32>,
    alpha_keys: HashMap<AlphaKey, u32>,
    /// Exact mode: written index per record text (rendered with the index
    /// [`UNSET`] in place of its own).
    exact_keys: HashMap<Box<str>, u32>,
    /// Strip mode: the alpha-equivalence class of every store expression
    /// (`mdata` erased), computed before writing, so that an expression
    /// alpha-equal to one written already is looked up *before* its children
    /// and binder names are visited, as LeanExport's `visitedExprs` lookup
    /// (keyed by `Expr.eqv`) comes first in `dumpExprAux`.
    alpha_class: Vec<u32>,
    /// Strip mode: written index per class ([`UNSET`] when not written).
    class_out: Vec<u32>,
    next_expr: u32,
    /// Store `Level.param n` record per name index.
    param_levels: HashMap<NameIdx, LevelIdx>,
    /// Per store declaration: 0 not selected, 1 selected and not started,
    /// 2 started, 3 written.
    state: Vec<u8>,
    /// Introducing declaration of every name of a selected declaration.
    by_name: HashMap<NameIdx, usize>,
    /// Per expression: the walk (`dep_epoch`) that last visited it.
    dep_seen: Vec<u32>,
    dep_epoch: u32,
    eq_decl: Option<usize>,
    nat_decl: Option<usize>,
    char_of_nat_decl: Option<usize>,
    string_of_list_decl: Option<usize>,
}

const NOT_SELECTED: u8 = 0;
const SELECTED: u8 = 1;
const STARTED: u8 = 2;
const WRITTEN: u8 = 3;

impl<'s, W: Write> Writer<'s, W> {
    fn new(
        store: &'s RecordStore,
        selection: &[usize],
        options: WriteOptions,
        out: W,
    ) -> io::Result<Self> {
        let mut state = vec![NOT_SELECTED; store.decls.len()];
        let mut by_name = HashMap::new();
        for &d in selection {
            let rec = store
                .decls
                .get(d)
                .ok_or_else(|| bad(format!("selected declaration {d} out of range")))?;
            state[d] = SELECTED;
            for n in rec.introduced_names() {
                by_name.entry(n).or_insert(d);
            }
        }
        let find = |name: &Name| -> Option<usize> {
            store
                .kernel_names()
                .iter()
                .position(|n| n == name)
                .and_then(|i| u32::try_from(i).ok())
                .and_then(|i| by_name.get(&i).copied())
        };
        let nat_decl = find(&Name::str("Nat"));
        let eq_decl = find(&Name::str("Eq"));
        let char_of_nat_decl = find(&Name::str("Char").append_str("ofNat"));
        let string_of_list_decl = find(&Name::str("String").append_str("ofList"));
        let mut name_map = vec![UNSET; store.names.len()];
        if let Some(slot) = name_map.first_mut() {
            *slot = 0;
        }
        let mut level_map = vec![UNSET; store.levels.len()];
        if let Some(slot) = level_map.first_mut() {
            *slot = 0;
        }
        let alpha_class = if options.strip_mdata {
            alpha_classes(store)?
        } else {
            Vec::new()
        };
        Ok(Self {
            store,
            options,
            out,
            line: String::with_capacity(256),
            stats: WriteStats::default(),
            name_map,
            next_name: 1,
            level_keys: HashMap::new(),
            level_map,
            next_level: 1,
            expr_map: vec![UNSET; store.exprs.len()],
            alpha_keys: HashMap::new(),
            exact_keys: HashMap::new(),
            class_out: vec![UNSET; alpha_class.iter().max().map_or(0, |&m| m as usize + 1)],
            alpha_class,
            next_expr: 0,
            param_levels: store.param_levels(),
            state,
            by_name,
            dep_seen: vec![0; store.exprs.len()],
            dep_epoch: 0,
            eq_decl,
            nat_decl,
            char_of_nat_decl,
            string_of_list_decl,
        })
    }

    fn flush_line(&mut self) -> io::Result<()> {
        self.line.push('\n');
        self.out.write_all(self.line.as_bytes())?;
        self.line.clear();
        Ok(())
    }

    fn header(&mut self) -> io::Result<()> {
        let m = &self.store.meta;
        self.line.push_str("{\"meta\":{\"exporter\":{\"name\":");
        push_json_str(&mut self.line, EXPORTER_NAME);
        self.line.push_str(",\"version\":");
        push_json_str(&mut self.line, EXPORTER_VERSION);
        self.line.push_str("},\"format\":{\"version\":");
        push_json_str(&mut self.line, NDJSON_FORMAT_VERSION);
        self.line.push_str("},\"lean\":{\"githash\":");
        let githash = m.lean_githash.clone();
        let version = m.lean_version.clone();
        push_json_str(&mut self.line, &githash);
        self.line.push_str(",\"version\":");
        push_json_str(&mut self.line, &version);
        self.line.push_str("}}}");
        self.flush_line()
    }

    // --- Names and levels ------------------------------------------------

    /// Write a name (prefixes first) and return its written index.
    fn emit_name(&mut self, idx: NameIdx) -> io::Result<u32> {
        let mut chain = Vec::new();
        let mut cur = idx;
        loop {
            let slot = *self
                .name_map
                .get(cur as usize)
                .ok_or_else(|| bad(format!("name index {cur} out of range")))?;
            if slot != UNSET {
                break;
            }
            chain.push(cur);
            cur = match self.store.names.get(cur as usize) {
                Some(NameRec::Str { pre, .. } | NameRec::Num { pre, .. }) => *pre,
                Some(NameRec::Anonymous) | None => {
                    return Err(bad(format!("name index {cur} has no prefix")));
                }
            };
        }
        while let Some(i) = chain.pop() {
            let out = self.next_name;
            self.next_name += 1;
            match self.store.names.get(i as usize) {
                Some(NameRec::Str { pre, s }) => {
                    let pre_out = self.name_map[*pre as usize];
                    self.line.push_str("{\"in\":");
                    push_u64(&mut self.line, u64::from(out));
                    self.line.push_str(",\"str\":{\"pre\":");
                    push_u64(&mut self.line, u64::from(pre_out));
                    self.line.push_str(",\"str\":");
                    push_json_str(&mut self.line, s);
                    self.line.push_str("}}");
                }
                Some(NameRec::Num { pre, i: n }) => {
                    let pre_out = self.name_map[*pre as usize];
                    self.line.push_str("{\"in\":");
                    push_u64(&mut self.line, u64::from(out));
                    self.line.push_str(",\"num\":{\"i\":");
                    push_u64(&mut self.line, *n);
                    self.line.push_str(",\"pre\":");
                    push_u64(&mut self.line, u64::from(pre_out));
                    self.line.push_str("}}");
                }
                _ => return Err(bad(format!("name index {i} is not a record"))),
            }
            self.flush_line()?;
            self.stats.names += 1;
            self.name_map[i as usize] = out;
        }
        Ok(self.name_map[idx as usize])
    }

    fn emit_names(&mut self, idxs: &[NameIdx]) -> io::Result<Vec<u32>> {
        idxs.iter().map(|&n| self.emit_name(n)).collect()
    }

    /// Write a level record keyed by its written children (once) and return
    /// its written index.
    fn emit_level_key(&mut self, key: LevelKey) -> io::Result<u32> {
        if let Some(&i) = self.level_keys.get(&key) {
            return Ok(i);
        }
        let out = self.next_level;
        self.next_level += 1;
        self.line.push_str("{\"il\":");
        push_u64(&mut self.line, u64::from(out));
        match key {
            LevelKey::Succ(a) => {
                self.line.push_str(",\"succ\":");
                push_u64(&mut self.line, u64::from(a));
            }
            LevelKey::Max(a, b) | LevelKey::IMax(a, b) => {
                self.line.push_str(if matches!(key, LevelKey::Max(..)) {
                    ",\"max\":["
                } else {
                    ",\"imax\":["
                });
                push_u64(&mut self.line, u64::from(a));
                self.line.push(',');
                push_u64(&mut self.line, u64::from(b));
                self.line.push(']');
            }
            LevelKey::Param(n) => {
                self.line.push_str(",\"param\":");
                push_u64(&mut self.line, u64::from(n));
            }
        }
        self.line.push('}');
        self.flush_line()?;
        self.stats.levels += 1;
        self.level_keys.insert(key, out);
        Ok(out)
    }

    /// Write a store level (children first) and return its written index.
    fn emit_level(&mut self, root: LevelIdx) -> io::Result<u32> {
        enum Frame {
            Enter(u32),
            Exit(u32),
        }
        let mut stack = vec![Frame::Enter(root)];
        while let Some(frame) = stack.pop() {
            match frame {
                Frame::Enter(i) => {
                    let slot = *self
                        .level_map
                        .get(i as usize)
                        .ok_or_else(|| bad(format!("level index {i} out of range")))?;
                    if slot != UNSET {
                        continue;
                    }
                    match self.store.levels[i as usize] {
                        LevelRec::Zero => self.level_map[i as usize] = 0,
                        LevelRec::Param(n) => {
                            let n = self.emit_name(n)?;
                            let out = self.emit_level_key(LevelKey::Param(n))?;
                            self.level_map[i as usize] = out;
                        }
                        LevelRec::Succ(a) => {
                            stack.push(Frame::Exit(i));
                            stack.push(Frame::Enter(a));
                        }
                        LevelRec::Max(a, b) | LevelRec::IMax(a, b) => {
                            stack.push(Frame::Exit(i));
                            stack.push(Frame::Enter(b));
                            stack.push(Frame::Enter(a));
                        }
                    }
                }
                Frame::Exit(i) => {
                    let key = match self.store.levels[i as usize] {
                        LevelRec::Succ(a) => LevelKey::Succ(self.level_out(a)?),
                        LevelRec::Max(a, b) => {
                            LevelKey::Max(self.level_out(a)?, self.level_out(b)?)
                        }
                        LevelRec::IMax(a, b) => {
                            LevelKey::IMax(self.level_out(a)?, self.level_out(b)?)
                        }
                        LevelRec::Zero | LevelRec::Param(_) => continue,
                    };
                    let out = self.emit_level_key(key)?;
                    self.level_map[i as usize] = out;
                }
            }
        }
        self.level_out(root)
    }

    fn level_out(&self, i: LevelIdx) -> io::Result<u32> {
        match self.level_map.get(i as usize) {
            Some(&v) if v != UNSET => Ok(v),
            _ => Err(bad(format!("level {i} not written"))),
        }
    }

    /// `dumpUparams`: the parameter names, then a `Level.param` record for
    /// each. Returns the written name indices.
    fn emit_uparams(&mut self, lps: &[NameIdx]) -> io::Result<Vec<u32>> {
        let names = self.emit_names(lps)?;
        for (&n, &out) in lps.iter().zip(&names) {
            match self.param_levels.get(&n).copied() {
                Some(l) => {
                    self.emit_level(l)?;
                }
                None => {
                    self.emit_level_key(LevelKey::Param(out))?;
                }
            }
        }
        Ok(names)
    }

    // --- Expressions -------------------------------------------------------

    fn expr_out(&self, i: ExprIdx) -> io::Result<u32> {
        match self.expr_map.get(i as usize) {
            Some(&v) if v != UNSET => Ok(v),
            _ => Err(bad(format!("expression {i} not written"))),
        }
    }

    /// Begin an expression record: returns `Some(index)` when a new record is
    /// to be written (the line has been started), or the existing index of an
    /// alpha-equal record in strip mode.
    fn begin_expr(&mut self, key: Option<AlphaKey>) -> Result<u32, u32> {
        if let Some(key) = key {
            if let Some(&i) = self.alpha_keys.get(&key) {
                return Err(i);
            }
            self.alpha_keys.insert(key, self.next_expr);
        }
        let out = self.next_expr;
        self.next_expr += 1;
        Ok(out)
    }

    fn finish_expr(&mut self, src: ExprIdx, out: u32) -> io::Result<()> {
        self.flush_line()?;
        self.stats.exprs += 1;
        self.expr_map[src as usize] = out;
        self.note_class(src, out);
        Ok(())
    }

    /// Strip mode: expression `src` is written as `out`; so is its class.
    fn note_class(&mut self, src: ExprIdx, out: u32) {
        if let Some(&c) = self.alpha_class.get(src as usize) {
            if let Some(slot) = self.class_out.get_mut(c as usize) {
                if *slot == UNSET {
                    *slot = out;
                }
            }
        }
    }

    /// Write an expression (children first, in LeanExport's order) and
    /// return its written index.
    fn emit_expr(&mut self, root: ExprIdx) -> io::Result<u32> {
        enum Frame {
            Enter(u32),
            Exit(u32),
        }
        let strip = self.options.strip_mdata;
        let mut stack = vec![Frame::Enter(root)];
        while let Some(frame) = stack.pop() {
            match frame {
                Frame::Enter(i) => {
                    let slot = *self
                        .expr_map
                        .get(i as usize)
                        .ok_or_else(|| bad(format!("expression index {i} out of range")))?;
                    if slot != UNSET {
                        continue;
                    }
                    if strip {
                        // An alpha-equal expression written already stands
                        // for this one: nothing of it is visited.
                        let c = self.alpha_class.get(i as usize).copied().unwrap_or(UNSET);
                        if let Some(&o) = self.class_out.get(c as usize) {
                            if o != UNSET {
                                self.expr_map[i as usize] = o;
                                continue;
                            }
                        }
                    }
                    let store = self.store;
                    match &store.exprs[i as usize] {
                        ExprRec::BVar(n) => {
                            let key = strip.then_some(AlphaKey::BVar(*n));
                            self.leaf(i, key, |line, out| {
                                line.push_str("{\"bvar\":");
                                push_u64(line, u64::from(*n));
                                line.push_str(",\"ie\":");
                                push_u64(line, u64::from(out));
                                line.push('}');
                            })?;
                        }
                        ExprRec::Sort(l) => {
                            let l = self.emit_level(*l)?;
                            let key = strip.then_some(AlphaKey::Sort(l));
                            self.leaf(i, key, |line, out| {
                                line.push_str("{\"ie\":");
                                push_u64(line, u64::from(out));
                                line.push_str(",\"sort\":");
                                push_u64(line, u64::from(l));
                                line.push('}');
                            })?;
                        }
                        ExprRec::Const { name, us } => {
                            let n = self.emit_name(*name)?;
                            let mut ls = Vec::with_capacity(us.len());
                            for u in us.iter() {
                                ls.push(self.emit_level(*u)?);
                            }
                            let key = strip.then(|| AlphaKey::Const(n, ls.clone().into()));
                            self.leaf(i, key, |line, out| {
                                line.push_str("{\"const\":{\"name\":");
                                push_u64(line, u64::from(n));
                                line.push_str(",\"us\":");
                                push_u32_array(line, &ls);
                                line.push_str("},\"ie\":");
                                push_u64(line, u64::from(out));
                                line.push('}');
                            })?;
                        }
                        ExprRec::NatLit(v) => {
                            if let Some(d) = self.nat_decl {
                                self.emit_constant(d)?;
                            }
                            let key = strip.then(|| AlphaKey::Nat(v.clone()));
                            self.leaf(i, key, |line, out| {
                                line.push_str("{\"ie\":");
                                push_u64(line, u64::from(out));
                                line.push_str(",\"natVal\":\"");
                                line.push_str(&v.to_string());
                                line.push_str("\"}");
                            })?;
                        }
                        ExprRec::StrLit(s) => {
                            if let Some(d) = self.char_of_nat_decl {
                                self.emit_constant(d)?;
                            }
                            if let Some(d) = self.string_of_list_decl {
                                self.emit_constant(d)?;
                            }
                            let key = strip.then(|| AlphaKey::Str(s.clone()));
                            self.leaf(i, key, |line, out| {
                                line.push_str("{\"ie\":");
                                push_u64(line, u64::from(out));
                                line.push_str(",\"strVal\":");
                                push_json_str(line, s);
                                line.push('}');
                            })?;
                        }
                        ExprRec::Lam(b) | ExprRec::ForallE(b) => {
                            self.emit_name(b.name)?;
                            stack.push(Frame::Exit(i));
                            stack.push(Frame::Enter(b.body));
                            stack.push(Frame::Enter(b.ty));
                        }
                        ExprRec::LetE {
                            name,
                            ty,
                            value,
                            body,
                            ..
                        } => {
                            self.emit_name(*name)?;
                            stack.push(Frame::Exit(i));
                            stack.push(Frame::Enter(*body));
                            stack.push(Frame::Enter(*value));
                            stack.push(Frame::Enter(*ty));
                        }
                        ExprRec::App { fun, arg } => {
                            stack.push(Frame::Exit(i));
                            stack.push(Frame::Enter(*arg));
                            stack.push(Frame::Enter(*fun));
                        }
                        ExprRec::MData { expr, .. } => {
                            stack.push(Frame::Exit(i));
                            stack.push(Frame::Enter(*expr));
                        }
                        ExprRec::Proj {
                            type_name,
                            structure,
                            ..
                        } => {
                            self.emit_name(*type_name)?;
                            stack.push(Frame::Exit(i));
                            stack.push(Frame::Enter(*structure));
                        }
                    }
                }
                Frame::Exit(i) => self.exit_expr(i, strip)?,
            }
        }
        self.expr_out(root)
    }

    /// Write a leaf expression record.
    fn leaf(
        &mut self,
        i: ExprIdx,
        key: Option<AlphaKey>,
        render: impl Fn(&mut String, u32),
    ) -> io::Result<()> {
        self.place(i, key, &render)
    }

    /// Write expression record `i` (or reuse an equal one: alpha-equal in
    /// strip mode, of equal text in exact mode).
    fn place(
        &mut self,
        i: ExprIdx,
        key: Option<AlphaKey>,
        render: &dyn Fn(&mut String, u32),
    ) -> io::Result<()> {
        let exact = if self.options.exact && !self.options.strip_mdata {
            let mut text = String::new();
            render(&mut text, UNSET);
            if let Some(&existing) = self.exact_keys.get(text.as_str()) {
                self.expr_map[i as usize] = existing;
                return Ok(());
            }
            Some(text.into_boxed_str())
        } else {
            None
        };
        match self.begin_expr(key) {
            Ok(out) => {
                if let Some(text) = exact {
                    self.exact_keys.insert(text, out);
                }
                render(&mut self.line, out);
                self.finish_expr(i, out)
            }
            Err(existing) => {
                self.expr_map[i as usize] = existing;
                self.note_class(i, existing);
                Ok(())
            }
        }
    }

    /// Write an inner expression record once its children are written.
    fn exit_expr(&mut self, i: ExprIdx, strip: bool) -> io::Result<()> {
        let store = self.store;
        let rec = &store.exprs[i as usize];
        if strip {
            if let ExprRec::MData { expr, .. } = rec {
                // `removeMData`: the annotated expression stands for it.
                let out = self.expr_out(*expr)?;
                self.expr_map[i as usize] = out;
                self.note_class(i, out);
                return Ok(());
            }
        }
        let key = |k: AlphaKey| strip.then_some(k);
        let (key, line): (Option<AlphaKey>, RenderFn<'s>) = match rec {
            ExprRec::App { fun, arg } => {
                let (f, a) = (self.expr_out(*fun)?, self.expr_out(*arg)?);
                (
                    key(AlphaKey::App(f, a)),
                    Box::new(move |line: &mut String, out: u32| {
                        line.push_str("{\"app\":{\"arg\":");
                        push_u64(line, u64::from(a));
                        line.push_str(",\"fn\":");
                        push_u64(line, u64::from(f));
                        line.push_str("},\"ie\":");
                        push_u64(line, u64::from(out));
                        line.push('}');
                    }),
                )
            }
            ExprRec::Lam(b) | ExprRec::ForallE(b) => {
                let is_lam = matches!(rec, ExprRec::Lam(_));
                let n = self.name_out(b.name)?;
                let (t, body) = (self.expr_out(b.ty)?, self.expr_out(b.body)?);
                let info = b.info;
                (
                    key(if is_lam {
                        AlphaKey::Lam(t, body)
                    } else {
                        AlphaKey::Pi(t, body)
                    }),
                    Box::new(move |line: &mut String, out: u32| {
                        let fields = |line: &mut String| {
                            line.push_str("{\"binderInfo\":");
                            push_json_str(line, binder_info_str(info));
                            line.push_str(",\"body\":");
                            push_u64(line, u64::from(body));
                            line.push_str(",\"name\":");
                            push_u64(line, u64::from(n));
                            line.push_str(",\"type\":");
                            push_u64(line, u64::from(t));
                            line.push('}');
                        };
                        if is_lam {
                            line.push_str("{\"ie\":");
                            push_u64(line, u64::from(out));
                            line.push_str(",\"lam\":");
                            fields(line);
                            line.push('}');
                        } else {
                            line.push_str("{\"forallE\":");
                            fields(line);
                            line.push_str(",\"ie\":");
                            push_u64(line, u64::from(out));
                            line.push('}');
                        }
                    }),
                )
            }
            ExprRec::LetE {
                name,
                ty,
                value,
                body,
                nondep,
            } => {
                let n = self.name_out(*name)?;
                let (t, v, b) = (
                    self.expr_out(*ty)?,
                    self.expr_out(*value)?,
                    self.expr_out(*body)?,
                );
                let nondep = *nondep && !strip;
                (
                    key(AlphaKey::Let(t, v, b)),
                    Box::new(move |line: &mut String, out: u32| {
                        line.push_str("{\"ie\":");
                        push_u64(line, u64::from(out));
                        line.push_str(",\"letE\":{\"body\":");
                        push_u64(line, u64::from(b));
                        line.push_str(",\"name\":");
                        push_u64(line, u64::from(n));
                        line.push_str(",\"nondep\":");
                        line.push_str(if nondep { "true" } else { "false" });
                        line.push_str(",\"type\":");
                        push_u64(line, u64::from(t));
                        line.push_str(",\"value\":");
                        push_u64(line, u64::from(v));
                        line.push_str("}}");
                    }),
                )
            }
            ExprRec::MData { data, expr } => {
                let e = self.expr_out(*expr)?;
                (
                    None,
                    Box::new(move |line: &mut String, out: u32| {
                        line.push_str("{\"ie\":");
                        push_u64(line, u64::from(out));
                        line.push_str(",\"mdata\":{\"data\":{");
                        for (k, entry) in data.iter().enumerate() {
                            if k > 0 {
                                line.push(',');
                            }
                            push_json_str(line, &entry.key);
                            line.push(':');
                            push_json_str(line, &entry.value);
                        }
                        line.push_str("},\"expr\":");
                        push_u64(line, u64::from(e));
                        line.push_str("}}");
                    }),
                )
            }
            ExprRec::Proj {
                type_name,
                idx,
                structure,
            } => {
                let n = self.name_out(*type_name)?;
                let s = self.expr_out(*structure)?;
                let idx = *idx;
                (
                    key(AlphaKey::Proj(n, idx, s)),
                    Box::new(move |line: &mut String, out: u32| {
                        line.push_str("{\"ie\":");
                        push_u64(line, u64::from(out));
                        line.push_str(",\"proj\":{\"idx\":");
                        push_u64(line, u64::from(idx));
                        line.push_str(",\"struct\":");
                        push_u64(line, u64::from(s));
                        line.push_str(",\"typeName\":");
                        push_u64(line, u64::from(n));
                        line.push_str("}}");
                    }),
                )
            }
            _ => return Err(bad(format!("leaf expression {i} on the exit stack"))),
        };
        self.place(i, key, &*line)
    }

    fn name_out(&self, i: NameIdx) -> io::Result<u32> {
        match self.name_map.get(i as usize) {
            Some(&v) if v != UNSET => Ok(v),
            _ => Err(bad(format!("name {i} not written"))),
        }
    }

    // --- Declarations ------------------------------------------------------

    /// The selected declarations, not yet started, whose constants the
    /// expressions of `d` use, in order of first use: Lean's
    /// `Expr.getUsedConstants` of each root in turn (`dumpDeps`), which
    /// visits subterms left to right, function before argument, binder type
    /// before body, and counts a projection's structure name as used; its
    /// visited set is per call, so each root is walked afresh. A quotient
    /// record depends on `Eq` only (`dumpConstant` on a quotient writes `Eq`
    /// and then the four quotient records, with no `dumpDeps`).
    fn dependencies(&mut self, d: usize) -> Vec<usize> {
        let store = self.store;
        let mut deps = Vec::new();
        let push = |dd: usize, state: &[u8], deps: &mut Vec<usize>| {
            if dd != d && state[dd] == SELECTED && !deps.contains(&dd) {
                deps.push(dd);
            }
        };
        if matches!(store.decls[d], DeclRec::Quot { .. }) {
            if let Some(eq) = self.eq_decl {
                push(eq, &self.state, &mut deps);
            }
            return deps;
        }
        let mut stack: Vec<u32> = Vec::new();
        for root in store.decls[d].expr_roots() {
            self.dep_epoch = self.dep_epoch.wrapping_add(1);
            if self.dep_epoch == 0 {
                self.dep_seen.iter_mut().for_each(|x| *x = 0);
                self.dep_epoch = 1;
            }
            let epoch = self.dep_epoch;
            stack.push(root);
            while let Some(i) = stack.pop() {
                match self.dep_seen.get_mut(i as usize) {
                    Some(seen) if *seen != epoch => *seen = epoch,
                    _ => continue,
                }
                let rec = &store.exprs[i as usize];
                let used = match rec {
                    ExprRec::Const { name, .. } => Some(*name),
                    ExprRec::Proj { type_name, .. } => Some(*type_name),
                    _ => None,
                };
                if let Some(dd) = used.and_then(|n| self.by_name.get(&n).copied()) {
                    push(dd, &self.state, &mut deps);
                }
                let children: Vec<u32> = rec.children().collect();
                stack.extend(children.into_iter().rev());
            }
        }
        deps
    }

    /// The selected quotient records, in LeanExport's order.
    fn quot_group(&self) -> Vec<usize> {
        let mut group: Vec<(u8, usize)> = Vec::new();
        for (i, rec) in self.store.decls.iter().enumerate() {
            if let DeclRec::Quot { kind, .. } = rec {
                if self.state[i] != NOT_SELECTED {
                    let rank = match kind {
                        QuotKind::Type => 0,
                        QuotKind::Mk => 1,
                        QuotKind::Lift => 2,
                        QuotKind::Ind => 3,
                    };
                    group.push((rank, i));
                }
            }
        }
        group.sort_unstable();
        group.into_iter().map(|(_, i)| i).collect()
    }

    /// `dumpConstant`: write a selected declaration after its dependencies.
    fn emit_constant(&mut self, start: usize) -> io::Result<()> {
        let mut work = vec![(start, false)];
        while let Some((d, deps_done)) = work.pop() {
            match (self.state.get(d).copied(), deps_done) {
                (Some(SELECTED), false) => {
                    self.state[d] = STARTED;
                    if matches!(self.store.decls[d], DeclRec::Quot { .. }) {
                        for q in self.quot_group() {
                            if self.state[q] == SELECTED {
                                self.state[q] = STARTED;
                            }
                        }
                    }
                    work.push((d, true));
                    let deps = self.dependencies(d);
                    work.extend(deps.into_iter().rev().map(|dd| (dd, false)));
                }
                (Some(STARTED), true) => self.emit_body(d)?,
                _ => {}
            }
        }
        Ok(())
    }

    fn emit_common(&mut self, c: &ConstRec) -> io::Result<(u32, Vec<u32>, u32)> {
        let n = self.emit_name(c.name)?;
        let lps = self.emit_uparams(&c.level_params)?;
        let t = self.emit_expr(c.ty)?;
        Ok((n, lps, t))
    }

    fn emit_body(&mut self, d: usize) -> io::Result<()> {
        let store = self.store;
        match &store.decls[d] {
            DeclRec::Axiom { common, is_unsafe } => {
                let (n, lps, t) = self.emit_common(common)?;
                self.line.push_str("{\"axiom\":{\"isUnsafe\":");
                push_bool(&mut self.line, *is_unsafe);
                self.push_lps_name_type(&lps, n, t);
                self.line.push_str("}}");
                self.finish_decl(d, 1)?;
            }
            DeclRec::Defn(v) => {
                let (n, lps, t) = self.emit_common(&v.common)?;
                let val = self.emit_expr(v.value)?;
                let all = self.emit_names(&v.all)?;
                self.line.push_str("{\"def\":{\"all\":");
                push_u32_array(&mut self.line, &all);
                self.line.push_str(",\"hints\":");
                match v.hints {
                    ReducibilityHint::Opaque => self.line.push_str("\"opaque\""),
                    ReducibilityHint::Abbrev => self.line.push_str("\"abbrev\""),
                    ReducibilityHint::Regular(h) => {
                        self.line.push_str("{\"regular\":");
                        push_u64(&mut self.line, u64::from(h));
                        self.line.push('}');
                    }
                }
                self.push_lps_name(&lps, n);
                self.line.push_str(",\"safety\":");
                push_json_str(&mut self.line, safety_str(v.safety));
                self.push_type_value(t, val);
                self.line.push_str("}}");
                self.finish_decl(d, 1)?;
            }
            DeclRec::Thm(v) => {
                let (n, lps, t) = self.emit_common(&v.common)?;
                let val = self.emit_expr(v.value)?;
                let all = self.emit_names(&v.all)?;
                self.line.push_str("{\"thm\":{\"all\":");
                push_u32_array(&mut self.line, &all);
                self.push_lps_name(&lps, n);
                self.push_type_value(t, val);
                self.line.push_str("}}");
                self.finish_decl(d, 1)?;
            }
            DeclRec::Opaque(v) => {
                let (n, lps, t) = self.emit_common(&v.common)?;
                let val = self.emit_expr(v.value)?;
                let all = self.emit_names(&v.all)?;
                self.line.push_str("{\"opaque\":{\"all\":");
                push_u32_array(&mut self.line, &all);
                self.line.push_str(",\"isUnsafe\":");
                push_bool(&mut self.line, v.is_unsafe);
                self.push_lps_name(&lps, n);
                self.push_type_value(t, val);
                self.line.push_str("}}");
                self.finish_decl(d, 1)?;
            }
            DeclRec::Quot { .. } => {
                for q in self.quot_group() {
                    if self.state[q] != STARTED {
                        continue;
                    }
                    if let DeclRec::Quot { common, kind } = &store.decls[q] {
                        let (n, lps, t) = self.emit_common(common)?;
                        self.line.push_str("{\"quot\":{\"kind\":");
                        push_json_str(&mut self.line, quot_kind_str(*kind));
                        self.push_lps_name_type(&lps, n, t);
                        self.line.push_str("}}");
                        self.finish_decl(q, 1)?;
                    }
                }
            }
            DeclRec::Inductive(b) => {
                let mut types = String::new();
                for (k, ty) in b.types.iter().enumerate() {
                    let (n, lps, t) = self.emit_common(&ty.common)?;
                    let all = self.emit_names(&ty.all)?;
                    let ctors = self.emit_names(&ty.ctors)?;
                    if k > 0 {
                        types.push(',');
                    }
                    types.push_str("{\"all\":");
                    push_u32_array(&mut types, &all);
                    types.push_str(",\"ctors\":");
                    push_u32_array(&mut types, &ctors);
                    types.push_str(",\"isRec\":");
                    push_bool(&mut types, ty.is_rec);
                    types.push_str(",\"isReflexive\":");
                    push_bool(&mut types, ty.is_reflexive);
                    types.push_str(",\"isUnsafe\":");
                    push_bool(&mut types, ty.is_unsafe);
                    types.push_str(",\"levelParams\":");
                    push_u32_array(&mut types, &lps);
                    types.push_str(",\"name\":");
                    push_u64(&mut types, u64::from(n));
                    types.push_str(",\"numIndices\":");
                    push_u64(&mut types, u64::from(ty.num_indices));
                    types.push_str(",\"numNested\":");
                    push_u64(&mut types, u64::from(ty.num_nested));
                    types.push_str(",\"numParams\":");
                    push_u64(&mut types, u64::from(ty.num_params));
                    types.push_str(",\"type\":");
                    push_u64(&mut types, u64::from(t));
                    types.push('}');
                }
                let mut ctors = String::new();
                for (k, c) in b.ctors.iter().enumerate() {
                    let (n, lps, t) = self.emit_common(&c.common)?;
                    let induct = self.emit_name(c.induct)?;
                    if k > 0 {
                        ctors.push(',');
                    }
                    ctors.push_str("{\"cidx\":");
                    push_u64(&mut ctors, u64::from(c.cidx));
                    ctors.push_str(",\"induct\":");
                    push_u64(&mut ctors, u64::from(induct));
                    ctors.push_str(",\"isUnsafe\":");
                    push_bool(&mut ctors, c.is_unsafe);
                    ctors.push_str(",\"levelParams\":");
                    push_u32_array(&mut ctors, &lps);
                    ctors.push_str(",\"name\":");
                    push_u64(&mut ctors, u64::from(n));
                    ctors.push_str(",\"numFields\":");
                    push_u64(&mut ctors, u64::from(c.num_fields));
                    ctors.push_str(",\"numParams\":");
                    push_u64(&mut ctors, u64::from(c.num_params));
                    ctors.push_str(",\"type\":");
                    push_u64(&mut ctors, u64::from(t));
                    ctors.push('}');
                }
                let mut recs = String::new();
                for (k, r) in b.recs.iter().enumerate() {
                    let (n, lps, t) = self.emit_common(&r.common)?;
                    let all = self.emit_names(&r.all)?;
                    let mut rules = String::from("[");
                    for (j, rule) in r.rules.iter().enumerate() {
                        let ctor = self.emit_name(rule.ctor)?;
                        let rhs = self.emit_expr(rule.rhs)?;
                        if j > 0 {
                            rules.push(',');
                        }
                        rules.push_str("{\"ctor\":");
                        push_u64(&mut rules, u64::from(ctor));
                        rules.push_str(",\"nfields\":");
                        push_u64(&mut rules, u64::from(rule.nfields));
                        rules.push_str(",\"rhs\":");
                        push_u64(&mut rules, u64::from(rhs));
                        rules.push('}');
                    }
                    rules.push(']');
                    if k > 0 {
                        recs.push(',');
                    }
                    recs.push_str("{\"all\":");
                    push_u32_array(&mut recs, &all);
                    recs.push_str(",\"isUnsafe\":");
                    push_bool(&mut recs, r.is_unsafe);
                    recs.push_str(",\"k\":");
                    push_bool(&mut recs, r.k);
                    recs.push_str(",\"levelParams\":");
                    push_u32_array(&mut recs, &lps);
                    recs.push_str(",\"name\":");
                    push_u64(&mut recs, u64::from(n));
                    recs.push_str(",\"numIndices\":");
                    push_u64(&mut recs, u64::from(r.num_indices));
                    recs.push_str(",\"numMinors\":");
                    push_u64(&mut recs, u64::from(r.num_minors));
                    recs.push_str(",\"numMotives\":");
                    push_u64(&mut recs, u64::from(r.num_motives));
                    recs.push_str(",\"numParams\":");
                    push_u64(&mut recs, u64::from(r.num_params));
                    recs.push_str(",\"rules\":");
                    recs.push_str(&rules);
                    recs.push_str(",\"type\":");
                    push_u64(&mut recs, u64::from(t));
                    recs.push('}');
                }
                self.line.push_str("{\"inductive\":{\"ctors\":[");
                self.line.push_str(&ctors);
                self.line.push_str("],\"recs\":[");
                self.line.push_str(&recs);
                self.line.push_str("],\"types\":[");
                self.line.push_str(&types);
                self.line.push_str("]}}");
                self.finish_decl(d, 1)?;
            }
        }
        Ok(())
    }

    fn push_lps_name(&mut self, lps: &[u32], n: u32) {
        self.line.push_str(",\"levelParams\":");
        push_u32_array(&mut self.line, lps);
        self.line.push_str(",\"name\":");
        push_u64(&mut self.line, u64::from(n));
    }

    fn push_lps_name_type(&mut self, lps: &[u32], n: u32, t: u32) {
        self.push_lps_name(lps, n);
        self.line.push_str(",\"type\":");
        push_u64(&mut self.line, u64::from(t));
    }

    fn push_type_value(&mut self, t: u32, v: u32) {
        self.line.push_str(",\"type\":");
        push_u64(&mut self.line, u64::from(t));
        self.line.push_str(",\"value\":");
        push_u64(&mut self.line, u64::from(v));
    }

    fn finish_decl(&mut self, d: usize, decls: usize) -> io::Result<()> {
        self.flush_line()?;
        self.stats.decl_records += 1;
        self.stats.decls += decls;
        self.state[d] = WRITTEN;
        Ok(())
    }
}

fn binder_info_str(b: BinderInfo) -> &'static str {
    match b {
        BinderInfo::Default => "default",
        BinderInfo::Implicit => "implicit",
        BinderInfo::StrictImplicit => "strictImplicit",
        BinderInfo::InstImplicit => "instImplicit",
    }
}

fn safety_str(s: DefinitionSafety) -> &'static str {
    match s {
        DefinitionSafety::Safe => "safe",
        DefinitionSafety::Unsafe => "unsafe",
        DefinitionSafety::Partial => "partial",
    }
}

fn quot_kind_str(k: QuotKind) -> &'static str {
    match k {
        QuotKind::Type => "type",
        QuotKind::Mk => "ctor",
        QuotKind::Lift => "lift",
        QuotKind::Ind => "ind",
    }
}

fn push_bool(out: &mut String, b: bool) {
    out.push_str(if b { "true" } else { "false" });
}

fn push_u64(out: &mut String, v: u64) {
    use std::fmt::Write as _;
    // Writing to a String cannot fail.
    let _ = write!(out, "{v}");
}

fn push_u32_array(out: &mut String, vs: &[u32]) {
    out.push('[');
    for (k, v) in vs.iter().enumerate() {
        if k > 0 {
            out.push(',');
        }
        push_u64(out, u64::from(*v));
    }
    out.push(']');
}

/// A JSON string as Lean's `Json.renderString` writes it
/// (`Lean/Data/Json/Printer.lean`, `escapeAux`): `"` and `\` escaped, `\n`
/// and `\r` as such, every other character below U+0020 as `\u` with four
/// lowercase hex digits (`Nat.digitChar`), everything else verbatim.
pub fn push_json_str(out: &mut String, s: &str) {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c if (c as u32) < 0x20 => {
                let n = c as u32 as usize;
                out.push_str("\\u");
                for shift in [12usize, 8, 4, 0] {
                    out.push(char::from(HEX[(n >> shift) & 0xf]));
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
}
