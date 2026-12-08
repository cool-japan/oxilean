//! The structural hash of a constant (gatekeeper GK-2, Rust part), over the
//! cache's records.
//!
//! The same hash as `libraryprobe hash` computes from a fresh Lean
//! environment (`tools/lean-library-dump/probe/Probe.lean`, namespace `LP.H`)
//! and `gates/check_const_hash.py` computes from an export file; it is
//! defined in `tools/lean-library-dump/RECORDS.md` section 10. Values are
//! hashed parsed: a Nat literal as the decimal text of its [`BigNat`] (the
//! text Lean's `toString` gives), a string literal as its UTF-8 bytes, an
//! `mdata` entry as its key and value texts.
//!
//! Each constant gets three strengths of type, value and "rest" (the other
//! fields, recursor rules included): `full` (what `Expr.equal`
//! distinguishes: binder names, binder infos, `mdata`, `nondep`), `nn`
//! (without binder names) and `nnbi` (without binder names and binder
//! infos), plus its kind and level parameters, keyed by the hash of its name.
//!
//! [`BigNat`]: oxilean_kernel::BigNat

use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::Path;

use oxilean_export::records::{ExprRec, LevelRec, NameRec};
use oxilean_export::RecordStore;
use oxilean_kernel::{BinderInfo, DefinitionSafety, QuotKind, ReducibilityHint};

use crate::compare::DeclPart;
use crate::error::{LibraryError, LibraryResult};

const MASK_PRIME: u64 = 0x0000_0100_0000_01b3;
const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;

fn mix(h: u64, x: u64) -> u64 {
    let h = (h ^ x).wrapping_mul(MASK_PRIME);
    h ^ (h >> 29)
}

fn mixs(tag: u64, xs: &[u64]) -> u64 {
    xs.iter().fold(tag, |h, &x| mix(h, x))
}

/// FNV-1a over the UTF-8 bytes of `s`.
#[must_use]
pub fn hstr(s: &str) -> u64 {
    s.bytes().fold(FNV_OFFSET, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(MASK_PRIME)
    })
}

/// The hash of a kernel name (as the hash of its name records: anonymous
/// `1`, a string component `mixs(2, [prefix, hstr(s)])`, a numeric one
/// `mixs(3, [prefix, i])`).
#[must_use]
pub fn name_hash(n: &oxilean_kernel::Name) -> u64 {
    use oxilean_kernel::NameView;
    let mut chain = Vec::new();
    let mut cur = n.clone();
    loop {
        let next = match cur.view() {
            NameView::Anonymous => break,
            NameView::Str(p, _) | NameView::Num(p, _) => p.clone(),
        };
        chain.push(cur);
        cur = next;
    }
    chain.iter().rev().fold(1, |h, m| match m.view() {
        NameView::Str(_, s) => mixs(2, &[h, hstr(s)]),
        NameView::Num(_, i) => mixs(3, &[h, i]),
        NameView::Anonymous => h,
    })
}

fn binder_info_code(bi: BinderInfo) -> u64 {
    match bi {
        BinderInfo::Default => 0,
        BinderInfo::Implicit => 1,
        BinderInfo::StrictImplicit => 2,
        BinderInfo::InstImplicit => 3,
    }
}

/// The hash line of one constant: kind, level parameters, and type / value /
/// rest at the three strengths (`full`, `nn`, `nnbi`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConstHash {
    /// The hash of the constant's name.
    pub name: u64,
    /// `axiom`, `defn`, `thm`, `opaque`, `quot`, `induct`, `ctor` or `rec`.
    pub kind: &'static str,
    /// The level parameter names.
    pub level_params: u64,
    /// Type, value, rest with everything (`Expr.equal`).
    pub full: [u64; 3],
    /// Without binder names.
    pub nn: [u64; 3],
    /// Without binder names and binder infos.
    pub nnbi: [u64; 3],
}

impl ConstHash {
    /// The weakest strength at which `self` and `other` differ, per field:
    /// `None` when the full hashes agree, else one label per differing
    /// field (`type:binder_names_only`, `value:binder_info`,
    /// `rest:structure`, `kind`, `levelParams`).
    #[must_use]
    pub fn diff(&self, other: &ConstHash) -> Option<String> {
        let mut issues: Vec<String> = Vec::new();
        if self.kind != other.kind {
            issues.push("kind".to_string());
        }
        if self.level_params != other.level_params {
            issues.push("levelParams".to_string());
        }
        for (k, label) in ["type", "value", "rest"].iter().enumerate() {
            if self.full[k] != other.full[k] {
                let why = if self.nn[k] == other.nn[k] {
                    "binder_names_only"
                } else if self.nnbi[k] == other.nnbi[k] {
                    "binder_info"
                } else {
                    "structure"
                };
                issues.push(format!("{label}:{why}"));
            }
        }
        if issues.is_empty() {
            None
        } else {
            Some(issues.join("+"))
        }
    }
}

/// A fault planted into the hasher's input (the planted-fault tests of the
/// hash gate): what a wrong cache builder or reader would hand over.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HashPlant {
    /// No fault.
    #[default]
    None,
    /// The first binder of the store with a named binder is read under
    /// another name (a cache builder that rewrites a binder name).
    BinderName,
    /// The first Nat literal of the store is read as one more (a reader
    /// that misparses a literal).
    NatLiteral,
}

/// The hashes of every name, level and expression of one record store.
pub struct StoreHasher<'a> {
    store: &'a RecordStore,
    names: Vec<u64>,
    levels: Vec<u64>,
    exprs: Vec<[u64; 3]>,
    /// The expression the plant was applied to, if any.
    pub planted_at: Option<u32>,
}

impl<'a> StoreHasher<'a> {
    /// Hash every record of `store` (children have smaller indices, the
    /// store's invariant), with `plant` applied.
    ///
    /// # Errors
    /// A reference to a record that is not an earlier one.
    pub fn new(store: &'a RecordStore, plant: HashPlant) -> LibraryResult<Self> {
        let bad = |what: &str, i: usize| {
            LibraryError::Invalid(format!("hash: {what} {i} refers forward"))
        };
        let mut names: Vec<u64> = Vec::with_capacity(store.names.len());
        for (i, n) in store.names.iter().enumerate() {
            let get = |p: u32| names.get(p as usize).copied().ok_or_else(|| bad("name", i));
            let h = match n {
                NameRec::Anonymous => 1,
                NameRec::Str { pre, s } => mixs(2, &[get(*pre)?, hstr(s)]),
                NameRec::Num { pre, i } => mixs(3, &[get(*pre)?, *i]),
            };
            names.push(h);
        }
        let name_of = |p: u32, i: usize| {
            names
                .get(p as usize)
                .copied()
                .ok_or_else(|| bad("name use", i))
        };
        let mut levels: Vec<u64> = Vec::with_capacity(store.levels.len());
        for (i, l) in store.levels.iter().enumerate() {
            let get = |p: u32| {
                levels
                    .get(p as usize)
                    .copied()
                    .ok_or_else(|| bad("level", i))
            };
            let h = match l {
                LevelRec::Zero => 11,
                LevelRec::Succ(a) => mixs(12, &[get(*a)?]),
                LevelRec::Max(a, b) => mixs(13, &[get(*a)?, get(*b)?]),
                LevelRec::IMax(a, b) => mixs(14, &[get(*a)?, get(*b)?]),
                LevelRec::Param(n) => mixs(15, &[name_of(*n, i)?]),
            };
            levels.push(h);
        }
        let level_of = |p: u32, i: usize| {
            levels
                .get(p as usize)
                .copied()
                .ok_or_else(|| bad("level use", i))
        };
        let mut exprs: Vec<[u64; 3]> = Vec::with_capacity(store.exprs.len());
        let mut planted_at = None;
        for (i, e) in store.exprs.iter().enumerate() {
            let get = |p: u32| {
                exprs
                    .get(p as usize)
                    .copied()
                    .ok_or_else(|| bad("expression", i))
            };
            let same = |h: u64| [h, h, h];
            let each = |tag: u64, f: &dyn Fn(usize) -> Vec<u64>| {
                [mixs(tag, &f(0)), mixs(tag, &f(1)), mixs(tag, &f(2))]
            };
            let h = match e {
                ExprRec::BVar(n) => same(mixs(21, &[u64::from(*n)])),
                ExprRec::Sort(l) => same(mixs(22, &[level_of(*l, i)?])),
                ExprRec::Const { name, us } => {
                    let mut xs = vec![name_of(*name, i)?];
                    for u in us.iter() {
                        xs.push(level_of(*u, i)?);
                    }
                    same(mixs(23, &xs))
                }
                ExprRec::App { fun, arg } => {
                    let (f, a) = (get(*fun)?, get(*arg)?);
                    each(24, &|k| vec![f[k], a[k]])
                }
                ExprRec::Lam(b) | ExprRec::ForallE(b) => {
                    let tag = if matches!(e, ExprRec::Lam(_)) { 25 } else { 26 };
                    let (t, body) = (get(b.ty)?, get(b.body)?);
                    let mut n = name_of(b.name, i)?;
                    if plant == HashPlant::BinderName && planted_at.is_none() && b.name != 0 {
                        n = mixs(2, &[n, hstr("planted")]);
                        planted_at = u32::try_from(i).ok();
                    }
                    let bi = binder_info_code(b.info);
                    [
                        mixs(tag, &[n, t[0], body[0], bi]),
                        mixs(tag, &[0, t[1], body[1], bi]),
                        mixs(tag, &[0, t[2], body[2], 0]),
                    ]
                }
                ExprRec::LetE {
                    name,
                    ty,
                    value,
                    body,
                    nondep,
                } => {
                    let (t, v, b) = (get(*ty)?, get(*value)?, get(*body)?);
                    let n = name_of(*name, i)?;
                    let nd = u64::from(*nondep);
                    [
                        mixs(27, &[n, t[0], v[0], b[0], nd]),
                        mixs(27, &[0, t[1], v[1], b[1], nd]),
                        mixs(27, &[0, t[2], v[2], b[2], nd]),
                    ]
                }
                ExprRec::NatLit(v) => {
                    let mut text = v.to_string();
                    if plant == HashPlant::NatLiteral && planted_at.is_none() {
                        text = v.succ().to_string();
                        planted_at = u32::try_from(i).ok();
                    }
                    same(mixs(28, &[hstr(&text)]))
                }
                ExprRec::StrLit(s) => same(mixs(29, &[hstr(s)])),
                ExprRec::MData { data, expr } => {
                    let entries: Vec<u64> = data
                        .iter()
                        .map(|d| mixs(41, &[hstr(&d.key), hstr(&d.value)]))
                        .collect();
                    let k = mixs(40, &entries);
                    let x = get(*expr)?;
                    each(30, &|j| vec![k, x[j]])
                }
                ExprRec::Proj {
                    type_name,
                    idx,
                    structure,
                } => {
                    let n = name_of(*type_name, i)?;
                    let s = get(*structure)?;
                    each(31, &|k| vec![n, u64::from(*idx), s[k]])
                }
            };
            exprs.push(h);
        }
        Ok(Self {
            store,
            names,
            levels,
            exprs,
            planted_at,
        })
    }

    /// The store the hasher was built on.
    #[must_use]
    pub fn store(&self) -> &'a RecordStore {
        self.store
    }

    /// The hash of name record `i`.
    ///
    /// # Errors
    /// An index out of range.
    pub fn name_at(&self, i: u32) -> LibraryResult<u64> {
        self.name(i)
    }

    /// The hashes (full, nn, nnbi) of expression record `i`.
    ///
    /// # Errors
    /// An index out of range.
    pub fn expr_at(&self, i: u32) -> LibraryResult<[u64; 3]> {
        self.expr(i)
    }

    fn name(&self, i: u32) -> LibraryResult<u64> {
        self.names
            .get(i as usize)
            .copied()
            .ok_or_else(|| LibraryError::Invalid(format!("hash: name {i} out of range")))
    }

    fn expr(&self, i: u32) -> LibraryResult<[u64; 3]> {
        self.exprs
            .get(i as usize)
            .copied()
            .ok_or_else(|| LibraryError::Invalid(format!("hash: expression {i} out of range")))
    }

    fn names_hash(&self, tag: u64, xs: &[u32]) -> LibraryResult<u64> {
        let hs = xs
            .iter()
            .map(|&n| self.name(n))
            .collect::<LibraryResult<Vec<_>>>()?;
        Ok(mixs(tag, &hs))
    }

    /// The level count of the store (for the planted-fault tests).
    #[must_use]
    pub fn level_count(&self) -> usize {
        self.levels.len()
    }

    /// The hash line of one constant of the store.
    ///
    /// # Errors
    /// An index out of range.
    pub fn constant(&self, part: &DeclPart) -> LibraryResult<ConstHash> {
        let c = part.common();
        let ty = self.expr(c.ty)?;
        let level_params = self.names_hash(50, &c.level_params)?;
        let one = |r: u64| [r, r, r];
        let (value, rest): ([u64; 3], [u64; 3]) = match part {
            DeclPart::Axiom(_, u) => ([0; 3], one(mixs(64, &[u64::from(*u)]))),
            DeclPart::Defn(d) => {
                let hints = match d.hints {
                    ReducibilityHint::Opaque => 1,
                    ReducibilityHint::Abbrev => 2,
                    ReducibilityHint::Regular(h) => mixs(3, &[u64::from(h)]),
                };
                let safety = match d.safety {
                    DefinitionSafety::Unsafe => 0,
                    DefinitionSafety::Safe => 1,
                    DefinitionSafety::Partial => 2,
                };
                (
                    self.expr(d.value)?,
                    one(mixs(60, &[hints, safety, self.names_hash(61, &d.all)?])),
                )
            }
            DeclPart::Thm(d) => (
                self.expr(d.value)?,
                one(mixs(62, &[self.names_hash(61, &d.all)?])),
            ),
            DeclPart::Opaque(d) => (
                self.expr(d.value)?,
                one(mixs(
                    63,
                    &[u64::from(d.is_unsafe), self.names_hash(61, &d.all)?],
                )),
            ),
            DeclPart::Quot(_, k) => {
                let code = match k {
                    QuotKind::Type => 0,
                    QuotKind::Mk => 1,
                    QuotKind::Lift => 2,
                    QuotKind::Ind => 3,
                };
                ([0; 3], one(mixs(65, &[code])))
            }
            DeclPart::Induct(d) => (
                [0; 3],
                one(mixs(
                    66,
                    &[
                        u64::from(d.num_params),
                        u64::from(d.num_indices),
                        self.names_hash(61, &d.all)?,
                        self.names_hash(61, &d.ctors)?,
                        u64::from(d.num_nested),
                        u64::from(d.is_rec),
                        u64::from(d.is_unsafe),
                        u64::from(d.is_reflexive),
                    ],
                )),
            ),
            DeclPart::Ctor(d) => (
                [0; 3],
                one(mixs(
                    67,
                    &[
                        self.name(d.induct)?,
                        u64::from(d.cidx),
                        u64::from(d.num_params),
                        u64::from(d.num_fields),
                        u64::from(d.is_unsafe),
                    ],
                )),
            ),
            DeclPart::Rec(d) => {
                let all = self.names_hash(61, &d.all)?;
                let mut rest = [0u64; 3];
                for (k, slot) in rest.iter_mut().enumerate() {
                    let mut rules = Vec::with_capacity(d.rules.len());
                    for r in &d.rules {
                        rules.push(mixs(
                            70,
                            &[
                                self.name(r.ctor)?,
                                u64::from(r.nfields),
                                self.expr(r.rhs)?[k],
                            ],
                        ));
                    }
                    *slot = mixs(
                        68,
                        &[
                            all,
                            u64::from(d.num_params),
                            u64::from(d.num_indices),
                            u64::from(d.num_motives),
                            u64::from(d.num_minors),
                            mixs(69, &rules),
                            u64::from(d.k),
                            u64::from(d.is_unsafe),
                        ],
                    );
                }
                ([0; 3], rest)
            }
        };
        Ok(ConstHash {
            name: self.name(c.name)?,
            kind: part.kind_label(),
            level_params,
            full: [ty[0], value[0], rest[0]],
            nn: [ty[1], value[1], rest[1]],
            nnbi: [ty[2], value[2], rest[2]],
        })
    }
}

/// One line of the probe's hash file: the constant's hashes and its name as
/// Lean prints it.
#[derive(Debug, Clone)]
pub struct ProbeHash {
    /// The hashes.
    pub hash: ConstHash,
    /// Lean's rendering of the name.
    pub display: String,
}

fn kind_static(k: &str) -> Option<&'static str> {
    [
        "axiom", "defn", "thm", "opaque", "quot", "induct", "ctor", "rec",
    ]
    .into_iter()
    .find(|x| *x == k)
}

/// Parse the text of a probe hash file (`libraryprobe hash`: name hash,
/// kind, level parameters, type/value/rest at full, nn, nnbi, display; hex
/// numbers, tab-separated).
///
/// # Errors
/// A malformed line (named by its number).
pub fn parse_probe_hashes(text: &str) -> LibraryResult<HashMap<u64, ProbeHash>> {
    let mut out = HashMap::new();
    for (ln, line) in text.lines().enumerate() {
        if line.is_empty() {
            continue;
        }
        let p: Vec<&str> = line.splitn(13, '\t').collect();
        let bad = || LibraryError::Invalid(format!("probe hash line {}: {line}", ln + 1));
        if p.len() != 13 {
            return Err(bad());
        }
        let hex = |s: &str| u64::from_str_radix(s, 16).map_err(|_| bad());
        let kind = kind_static(p[1]).ok_or_else(bad)?;
        let hash = ConstHash {
            name: hex(p[0])?,
            kind,
            level_params: hex(p[2])?,
            full: [hex(p[3])?, hex(p[4])?, hex(p[5])?],
            nn: [hex(p[6])?, hex(p[7])?, hex(p[8])?],
            nnbi: [hex(p[9])?, hex(p[10])?, hex(p[11])?],
        };
        out.insert(
            hash.name,
            ProbeHash {
                hash,
                display: p[12].to_string(),
            },
        );
    }
    Ok(out)
}

/// Read a probe hash file.
///
/// # Errors
/// An I/O error or a malformed line.
pub fn read_probe_hashes(path: &Path) -> LibraryResult<HashMap<u64, ProbeHash>> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| LibraryError::Invalid(format!("{}: {e}", path.display())))?;
    parse_probe_hashes(&text)
}

/// The outcome of comparing computed hashes with the probe's.
#[derive(Debug, Clone, Default)]
pub struct HashReport {
    /// Constants compared (computed and in the probe file).
    pub compared: u64,
    /// Of those, with a differing full hash.
    pub differing: u64,
    /// Computed constants the probe file lacks.
    pub not_in_probe: u64,
    /// Probe constants not computed (the excluded ones, for the full set).
    pub not_computed: u64,
    /// Up to 20 differences: Lean's name and what differs.
    pub examples: Vec<String>,
}

impl HashReport {
    /// Compare one computed line with the probe's.
    pub fn check(&mut self, probe: &HashMap<u64, ProbeHash>, h: &ConstHash) {
        match probe.get(&h.name) {
            None => {
                self.not_in_probe += 1;
                if self.examples.len() < 20 {
                    self.examples
                        .push(format!("not in the probe file: name hash {:016x}", h.name));
                }
            }
            Some(p) => {
                self.compared += 1;
                if let Some(why) = h.diff(&p.hash) {
                    self.differing += 1;
                    if self.examples.len() < 20 {
                        self.examples.push(format!("{}: {why}", p.display));
                    }
                }
            }
        }
    }

    /// One line for a report.
    #[must_use]
    pub fn render(&self, what: &str) -> String {
        let mut s = String::new();
        let _ = write!(
            s,
            "{what}: compared {}, differing {}, not in the probe file {}, probe constants not computed {}",
            self.compared, self.differing, self.not_in_probe, self.not_computed
        );
        for e in &self.examples {
            let _ = write!(s, "\n  {e}");
        }
        s
    }
}
