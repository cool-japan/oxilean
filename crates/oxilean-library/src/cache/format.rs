//! The cache's serialized form of `oxilean-export`'s record types.
//!
//! `oxilean-export`'s records (`oxilean_export::records`) and the kernel types
//! they hold (`Name`, `BigNat`, `BinderInfo`, …) belong to other crates, so
//! `oxicode`'s `Encode`/`Decode` cannot be implemented for them here (the
//! orphan rule). These are their mirrors, field for field, with total
//! conversions both ways: nothing a record says is dropped — `mdata` payloads
//! and `letE`'s `nondep` flag included (plan D7: "its records are
//! `oxilean-export`'s own record types, which carry `mdata` and `nondep`").
//! A decoded store is rebuilt through `RecordStore::from_parts`, which checks
//! every pool invariant again.

use oxicode::{Decode, Encode};
use oxilean_export::records::{
    BinderRec, ConstRec, CtorRec, DeclRec, DefnRec, ExprRec, InductTypeRec, InductiveRec, LevelRec,
    MDataEntry, NameRec, OpaqueRec, RecursorRec, RuleRec, ThmRec,
};
use oxilean_kernel::{BigNat, BinderInfo, DefinitionSafety, QuotKind, ReducibilityHint};

use crate::error::{LibraryError, LibraryResult};

/// A name record (index 0, the anonymous name, has none).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Encode, Decode)]
pub enum CName {
    /// `pre.s`.
    Str(u32, String),
    /// `pre.i`.
    Num(u32, u64),
}

/// A level record (index 0, `Level.zero`, has none).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Encode, Decode)]
pub enum CLevel {
    /// `succ`.
    Succ(u32),
    /// `max`.
    Max(u32, u32),
    /// `imax`.
    IMax(u32, u32),
    /// `param`.
    Param(u32),
}

/// A binder info.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Encode, Decode)]
pub enum CBinderInfo {
    /// `default`.
    Default,
    /// `implicit`.
    Implicit,
    /// `strictImplicit`.
    StrictImplicit,
    /// `instImplicit`.
    InstImplicit,
}

/// A binder (`lam` / `forallE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Encode, Decode)]
pub struct CBinder {
    /// The binder name.
    pub name: u32,
    /// The type.
    pub ty: u32,
    /// The body.
    pub body: u32,
    /// The binder info.
    pub info: CBinderInfo,
}

/// An expression record.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Encode, Decode)]
pub enum CExpr {
    /// `bvar`.
    BVar(u32),
    /// `sort`.
    Sort(u32),
    /// `const name us`.
    Const(u32, Vec<u32>),
    /// `app`.
    App(u32, u32),
    /// `lam`.
    Lam(CBinder),
    /// `forallE`.
    ForallE(CBinder),
    /// `letE` (name, type, value, body, nondep).
    LetE(u32, u32, u32, u32, bool),
    /// `natVal`, as the limbs of the number (least significant first).
    NatLit(Vec<u64>),
    /// `strVal`.
    StrLit(String),
    /// `mdata` (entries key/value text, in the file's order; expression).
    MData(Vec<(String, String)>, u32),
    /// `proj` (type name, index, structure).
    Proj(u32, u32, u32),
}

/// `name`, `levelParams`, `type`.
#[derive(Debug, Clone, PartialEq, Eq, Encode, Decode)]
pub struct CConst {
    /// The name.
    pub name: u32,
    /// The universe parameters.
    pub level_params: Vec<u32>,
    /// The type.
    pub ty: u32,
}

/// Reducibility hints.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Encode, Decode)]
pub enum CHints {
    /// `opaque`.
    Opaque,
    /// `abbrev`.
    Abbrev,
    /// `regular k`.
    Regular(u32),
}

/// Definition safety.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Encode, Decode)]
pub enum CSafety {
    /// `safe`.
    Safe,
    /// `unsafe`.
    Unsafe,
    /// `partial`.
    Partial,
}

/// A quotient primitive's kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Encode, Decode)]
pub enum CQuotKind {
    /// `type`.
    Type,
    /// `ctor`.
    Ctor,
    /// `lift`.
    Lift,
    /// `ind`.
    Ind,
}

/// One inductive type of an inductive record.
#[derive(Debug, Clone, PartialEq, Eq, Encode, Decode)]
pub struct CInductType {
    /// Name, universe parameters, type.
    pub common: CConst,
    /// `numParams`.
    pub num_params: u32,
    /// `numIndices`.
    pub num_indices: u32,
    /// `all`.
    pub all: Vec<u32>,
    /// `ctors`.
    pub ctors: Vec<u32>,
    /// `numNested`.
    pub num_nested: u32,
    /// `isRec`.
    pub is_rec: bool,
    /// `isReflexive`.
    pub is_reflexive: bool,
    /// `isUnsafe`.
    pub is_unsafe: bool,
}

/// One constructor.
#[derive(Debug, Clone, PartialEq, Eq, Encode, Decode)]
pub struct CCtor {
    /// Name, universe parameters, type.
    pub common: CConst,
    /// The inductive type.
    pub induct: u32,
    /// `cidx`.
    pub cidx: u32,
    /// `numParams`.
    pub num_params: u32,
    /// `numFields`.
    pub num_fields: u32,
    /// `isUnsafe`.
    pub is_unsafe: bool,
}

/// One recursor rule.
#[derive(Debug, Clone, PartialEq, Eq, Encode, Decode)]
pub struct CRule {
    /// The constructor.
    pub ctor: u32,
    /// `nfields`.
    pub nfields: u32,
    /// The right-hand side.
    pub rhs: u32,
}

/// One recursor.
#[derive(Debug, Clone, PartialEq, Eq, Encode, Decode)]
pub struct CRecursor {
    /// Name, universe parameters, type.
    pub common: CConst,
    /// `all`.
    pub all: Vec<u32>,
    /// `numParams`.
    pub num_params: u32,
    /// `numIndices`.
    pub num_indices: u32,
    /// `numMotives`.
    pub num_motives: u32,
    /// `numMinors`.
    pub num_minors: u32,
    /// The rules.
    pub rules: Vec<CRule>,
    /// `k`.
    pub k: bool,
    /// `isUnsafe`.
    pub is_unsafe: bool,
}

/// A declaration record.
#[derive(Debug, Clone, PartialEq, Eq, Encode, Decode)]
pub enum CDecl {
    /// `axiom` (common, isUnsafe).
    Axiom(CConst, bool),
    /// `def` (common, value, hints, safety, all).
    Defn(CConst, u32, CHints, CSafety, Vec<u32>),
    /// `thm` (common, value, all).
    Thm(CConst, u32, Vec<u32>),
    /// `opaque` (common, value, all, isUnsafe).
    Opaque(CConst, u32, Vec<u32>, bool),
    /// `quot` (common, kind).
    Quot(CConst, CQuotKind),
    /// `inductive` (types, constructors, recursors).
    Inductive(Vec<CInductType>, Vec<CCtor>, Vec<CRecursor>),
}

/// The mirror of a name record (`None` for the anonymous name).
#[must_use]
pub fn c_name(n: &NameRec) -> Option<CName> {
    {
        match n {
            NameRec::Anonymous => None,
            NameRec::Str { pre, s } => Some(CName::Str(*pre, s.to_string())),
            NameRec::Num { pre, i } => Some(CName::Num(*pre, *i)),
        }
    }
}

/// The name record of a mirror.
#[must_use]
pub fn name_rec(n: &CName) -> NameRec {
    match n {
        CName::Str(pre, s) => NameRec::Str {
            pre: *pre,
            s: s.clone().into_boxed_str(),
        },
        CName::Num(pre, i) => NameRec::Num { pre: *pre, i: *i },
    }
}

/// The mirror of a level record (`None` for the zero record).
#[must_use]
pub fn c_level(l: &LevelRec) -> Option<CLevel> {
    Some(match *l {
        LevelRec::Zero => return None,
        LevelRec::Succ(a) => CLevel::Succ(a),
        LevelRec::Max(a, b) => CLevel::Max(a, b),
        LevelRec::IMax(a, b) => CLevel::IMax(a, b),
        LevelRec::Param(n) => CLevel::Param(n),
    })
}

/// The level record of a mirror.
#[must_use]
pub fn level_rec(l: &CLevel) -> LevelRec {
    match *l {
        CLevel::Succ(a) => LevelRec::Succ(a),
        CLevel::Max(a, b) => LevelRec::Max(a, b),
        CLevel::IMax(a, b) => LevelRec::IMax(a, b),
        CLevel::Param(n) => LevelRec::Param(n),
    }
}

fn c_bi(b: BinderInfo) -> CBinderInfo {
    match b {
        BinderInfo::Default => CBinderInfo::Default,
        BinderInfo::Implicit => CBinderInfo::Implicit,
        BinderInfo::StrictImplicit => CBinderInfo::StrictImplicit,
        BinderInfo::InstImplicit => CBinderInfo::InstImplicit,
    }
}

fn bi(b: CBinderInfo) -> BinderInfo {
    match b {
        CBinderInfo::Default => BinderInfo::Default,
        CBinderInfo::Implicit => BinderInfo::Implicit,
        CBinderInfo::StrictImplicit => BinderInfo::StrictImplicit,
        CBinderInfo::InstImplicit => BinderInfo::InstImplicit,
    }
}

fn c_binder(b: &BinderRec) -> CBinder {
    CBinder {
        name: b.name,
        ty: b.ty,
        body: b.body,
        info: c_bi(b.info),
    }
}

fn binder(b: &CBinder) -> BinderRec {
    BinderRec {
        name: b.name,
        ty: b.ty,
        body: b.body,
        info: bi(b.info),
    }
}

/// The mirror of an expression record.
#[must_use]
pub fn c_expr(e: &ExprRec) -> CExpr {
    match e {
        ExprRec::BVar(i) => CExpr::BVar(*i),
        ExprRec::Sort(l) => CExpr::Sort(*l),
        ExprRec::Const { name, us } => CExpr::Const(*name, us.to_vec()),
        ExprRec::App { fun, arg } => CExpr::App(*fun, *arg),
        ExprRec::Lam(b) => CExpr::Lam(c_binder(b)),
        ExprRec::ForallE(b) => CExpr::ForallE(c_binder(b)),
        ExprRec::LetE {
            name,
            ty,
            value,
            body,
            nondep,
        } => CExpr::LetE(*name, *ty, *value, *body, *nondep),
        ExprRec::NatLit(n) => CExpr::NatLit(n.as_limbs().to_vec()),
        ExprRec::StrLit(s) => CExpr::StrLit(s.to_string()),
        ExprRec::MData { data, expr } => CExpr::MData(
            data.iter()
                .map(|d| (d.key.to_string(), d.value.to_string()))
                .collect(),
            *expr,
        ),
        ExprRec::Proj {
            type_name,
            idx,
            structure,
        } => CExpr::Proj(*type_name, *idx, *structure),
    }
}

/// The expression record of a mirror.
#[must_use]
pub fn expr_rec(e: &CExpr) -> ExprRec {
    match e {
        CExpr::BVar(i) => ExprRec::BVar(*i),
        CExpr::Sort(l) => ExprRec::Sort(*l),
        CExpr::Const(name, us) => ExprRec::Const {
            name: *name,
            us: us.clone().into_boxed_slice(),
        },
        CExpr::App(fun, arg) => ExprRec::App {
            fun: *fun,
            arg: *arg,
        },
        CExpr::Lam(b) => ExprRec::Lam(binder(b)),
        CExpr::ForallE(b) => ExprRec::ForallE(binder(b)),
        CExpr::LetE(name, ty, value, body, nondep) => ExprRec::LetE {
            name: *name,
            ty: *ty,
            value: *value,
            body: *body,
            nondep: *nondep,
        },
        CExpr::NatLit(limbs) => ExprRec::NatLit(Box::new(BigNat::from_limbs(limbs.clone()))),
        CExpr::StrLit(s) => ExprRec::StrLit(s.clone().into_boxed_str()),
        CExpr::MData(data, expr) => ExprRec::MData {
            data: data
                .iter()
                .map(|(k, v)| MDataEntry {
                    key: k.clone().into_boxed_str(),
                    value: v.clone().into_boxed_str(),
                })
                .collect(),
            expr: *expr,
        },
        CExpr::Proj(type_name, idx, structure) => ExprRec::Proj {
            type_name: *type_name,
            idx: *idx,
            structure: *structure,
        },
    }
}

impl CExpr {
    /// The expression children (the order of `ExprRec::children`).
    #[must_use]
    pub fn children(&self) -> Vec<u32> {
        match self {
            CExpr::BVar(_)
            | CExpr::Sort(_)
            | CExpr::Const(..)
            | CExpr::NatLit(_)
            | CExpr::StrLit(_) => Vec::new(),
            CExpr::App(f, a) => vec![*f, *a],
            CExpr::Lam(b) | CExpr::ForallE(b) => vec![b.ty, b.body],
            CExpr::LetE(_, t, v, b, _) => vec![*t, *v, *b],
            CExpr::MData(_, e) => vec![*e],
            CExpr::Proj(_, _, s) => vec![*s],
        }
    }
}

fn c_const(c: &ConstRec) -> CConst {
    CConst {
        name: c.name,
        level_params: c.level_params.to_vec(),
        ty: c.ty,
    }
}

fn const_rec(c: &CConst) -> ConstRec {
    ConstRec {
        name: c.name,
        level_params: c.level_params.clone().into_boxed_slice(),
        ty: c.ty,
    }
}

fn c_hints(h: ReducibilityHint) -> CHints {
    match h {
        ReducibilityHint::Opaque => CHints::Opaque,
        ReducibilityHint::Abbrev => CHints::Abbrev,
        ReducibilityHint::Regular(k) => CHints::Regular(k),
    }
}

fn hints(h: CHints) -> ReducibilityHint {
    match h {
        CHints::Opaque => ReducibilityHint::Opaque,
        CHints::Abbrev => ReducibilityHint::Abbrev,
        CHints::Regular(k) => ReducibilityHint::Regular(k),
    }
}

fn c_safety(s: DefinitionSafety) -> CSafety {
    match s {
        DefinitionSafety::Safe => CSafety::Safe,
        DefinitionSafety::Unsafe => CSafety::Unsafe,
        DefinitionSafety::Partial => CSafety::Partial,
    }
}

fn safety(s: CSafety) -> DefinitionSafety {
    match s {
        CSafety::Safe => DefinitionSafety::Safe,
        CSafety::Unsafe => DefinitionSafety::Unsafe,
        CSafety::Partial => DefinitionSafety::Partial,
    }
}

fn c_quot(k: QuotKind) -> CQuotKind {
    match k {
        QuotKind::Type => CQuotKind::Type,
        QuotKind::Mk => CQuotKind::Ctor,
        QuotKind::Lift => CQuotKind::Lift,
        QuotKind::Ind => CQuotKind::Ind,
    }
}

fn quot(k: CQuotKind) -> QuotKind {
    match k {
        CQuotKind::Type => QuotKind::Type,
        CQuotKind::Ctor => QuotKind::Mk,
        CQuotKind::Lift => QuotKind::Lift,
        CQuotKind::Ind => QuotKind::Ind,
    }
}

/// The mirror of an inductive type record.
#[must_use]
pub fn c_induct_type(t: &InductTypeRec) -> CInductType {
    CInductType {
        common: c_const(&t.common),
        num_params: t.num_params,
        num_indices: t.num_indices,
        all: t.all.to_vec(),
        ctors: t.ctors.to_vec(),
        num_nested: t.num_nested,
        is_rec: t.is_rec,
        is_reflexive: t.is_reflexive,
        is_unsafe: t.is_unsafe,
    }
}

fn induct_type(t: &CInductType) -> InductTypeRec {
    InductTypeRec {
        common: const_rec(&t.common),
        num_params: t.num_params,
        num_indices: t.num_indices,
        all: t.all.clone().into_boxed_slice(),
        ctors: t.ctors.clone().into_boxed_slice(),
        num_nested: t.num_nested,
        is_rec: t.is_rec,
        is_reflexive: t.is_reflexive,
        is_unsafe: t.is_unsafe,
    }
}

fn c_ctor(c: &CtorRec) -> CCtor {
    CCtor {
        common: c_const(&c.common),
        induct: c.induct,
        cidx: c.cidx,
        num_params: c.num_params,
        num_fields: c.num_fields,
        is_unsafe: c.is_unsafe,
    }
}

fn ctor(c: &CCtor) -> CtorRec {
    CtorRec {
        common: const_rec(&c.common),
        induct: c.induct,
        cidx: c.cidx,
        num_params: c.num_params,
        num_fields: c.num_fields,
        is_unsafe: c.is_unsafe,
    }
}

fn c_rec(r: &RecursorRec) -> CRecursor {
    CRecursor {
        common: c_const(&r.common),
        all: r.all.to_vec(),
        num_params: r.num_params,
        num_indices: r.num_indices,
        num_motives: r.num_motives,
        num_minors: r.num_minors,
        rules: r
            .rules
            .iter()
            .map(|x| CRule {
                ctor: x.ctor,
                nfields: x.nfields,
                rhs: x.rhs,
            })
            .collect(),
        k: r.k,
        is_unsafe: r.is_unsafe,
    }
}

fn rec(r: &CRecursor) -> RecursorRec {
    RecursorRec {
        common: const_rec(&r.common),
        all: r.all.clone().into_boxed_slice(),
        num_params: r.num_params,
        num_indices: r.num_indices,
        num_motives: r.num_motives,
        num_minors: r.num_minors,
        rules: r
            .rules
            .iter()
            .map(|x| RuleRec {
                ctor: x.ctor,
                nfields: x.nfields,
                rhs: x.rhs,
            })
            .collect(),
        k: r.k,
        is_unsafe: r.is_unsafe,
    }
}

/// The mirror of a declaration record.
#[must_use]
pub fn c_decl(d: &DeclRec) -> CDecl {
    match d {
        DeclRec::Axiom { common, is_unsafe } => CDecl::Axiom(c_const(common), *is_unsafe),
        DeclRec::Defn(x) => CDecl::Defn(
            c_const(&x.common),
            x.value,
            c_hints(x.hints),
            c_safety(x.safety),
            x.all.to_vec(),
        ),
        DeclRec::Thm(x) => CDecl::Thm(c_const(&x.common), x.value, x.all.to_vec()),
        DeclRec::Opaque(x) => {
            CDecl::Opaque(c_const(&x.common), x.value, x.all.to_vec(), x.is_unsafe)
        }
        DeclRec::Quot { common, kind } => CDecl::Quot(c_const(common), c_quot(*kind)),
        DeclRec::Inductive(b) => CDecl::Inductive(
            b.types.iter().map(c_induct_type).collect(),
            b.ctors.iter().map(c_ctor).collect(),
            b.recs.iter().map(c_rec).collect(),
        ),
    }
}

/// The declaration record of a mirror.
#[must_use]
pub fn decl_rec(d: &CDecl) -> DeclRec {
    match d {
        CDecl::Axiom(c, u) => DeclRec::Axiom {
            common: const_rec(c),
            is_unsafe: *u,
        },
        CDecl::Defn(c, v, h, s, all) => DeclRec::Defn(DefnRec {
            common: const_rec(c),
            value: *v,
            hints: hints(*h),
            safety: safety(*s),
            all: all.clone().into_boxed_slice(),
        }),
        CDecl::Thm(c, v, all) => DeclRec::Thm(ThmRec {
            common: const_rec(c),
            value: *v,
            all: all.clone().into_boxed_slice(),
        }),
        CDecl::Opaque(c, v, all, u) => DeclRec::Opaque(OpaqueRec {
            common: const_rec(c),
            value: *v,
            all: all.clone().into_boxed_slice(),
            is_unsafe: *u,
        }),
        CDecl::Quot(c, k) => DeclRec::Quot {
            common: const_rec(c),
            kind: quot(*k),
        },
        CDecl::Inductive(t, c, r) => DeclRec::Inductive(InductiveRec {
            types: t.iter().map(induct_type).collect(),
            ctors: c.iter().map(ctor).collect(),
            recs: r.iter().map(rec).collect(),
        }),
    }
}

/// The oxicode configuration of every cache payload, named explicitly so that
/// a change of oxicode's default cannot change what a cache means
/// (gatekeeper GK-18): little endian, variable-length integers (oxicode's
/// varint scheme), no size limit.
pub const CACHE_CONFIG: oxicode::config::Configuration<
    oxicode::config::LittleEndian,
    oxicode::config::Varint,
    oxicode::config::NoLimit,
> = oxicode::config::standard()
    .with_little_endian()
    .with_variable_int_encoding()
    .with_no_limit();

/// Encode a value with [`CACHE_CONFIG`].
///
/// # Errors
/// What the encoder reports.
pub fn encode<T: Encode>(v: &T) -> LibraryResult<Vec<u8>> {
    oxicode::encode_to_vec_with_config(v, CACHE_CONFIG)
        .map_err(|e| LibraryError::Invalid(format!("encode: {e}")))
}

/// Decode a value encoded by [`encode`]; trailing bytes are an error.
///
/// # Errors
/// Bytes that do not decode as `T`.
pub fn decode<T: Decode>(bytes: &[u8]) -> LibraryResult<T> {
    let (v, used): (T, usize) = oxicode::decode_from_slice_with_config(bytes, CACHE_CONFIG)
        .map_err(|e| LibraryError::Invalid(format!("decode: {e}")))?;
    if used != bytes.len() {
        return Err(LibraryError::Invalid(format!(
            "decode: {} trailing bytes",
            bytes.len() - used
        )));
    }
    Ok(v)
}

/// Decode a value encoded by [`encode`] from the front of `bytes`: the value
/// and the bytes after it.
///
/// # Errors
/// Bytes that do not start with a `T`.
pub fn decode_prefix<T: Decode>(bytes: &[u8]) -> LibraryResult<(T, &[u8])> {
    let (v, used): (T, usize) = oxicode::decode_from_slice_with_config(bytes, CACHE_CONFIG)
        .map_err(|e| LibraryError::Invalid(format!("decode: {e}")))?;
    let rest = bytes
        .get(used..)
        .ok_or_else(|| LibraryError::Invalid("decode: more bytes used than given".into()))?;
    Ok((v, rest))
}

impl CConst {
    fn refs_mut(&mut self, n: &mut dyn FnMut(&mut u32), e: &mut dyn FnMut(&mut u32)) {
        n(&mut self.name);
        for p in &mut self.level_params {
            n(p);
        }
        e(&mut self.ty);
    }
}

impl CDecl {
    /// Visit every name index and every expression index of the record (the
    /// fields of `DeclRec::referenced_names` and `DeclRec::expr_roots`).
    pub fn refs_mut(&mut self, n: &mut dyn FnMut(&mut u32), e: &mut dyn FnMut(&mut u32)) {
        match self {
            CDecl::Axiom(c, _) | CDecl::Quot(c, _) => c.refs_mut(n, e),
            CDecl::Defn(c, v, _, _, all) | CDecl::Thm(c, v, all) | CDecl::Opaque(c, v, all, _) => {
                c.refs_mut(n, e);
                e(v);
                for a in all {
                    n(a);
                }
            }
            CDecl::Inductive(types, ctors, recs) => {
                for t in types {
                    t.common.refs_mut(n, e);
                    for a in t.all.iter_mut().chain(t.ctors.iter_mut()) {
                        n(a);
                    }
                }
                for c in ctors {
                    c.common.refs_mut(n, e);
                    n(&mut c.induct);
                }
                for r in recs {
                    r.common.refs_mut(n, e);
                    for a in &mut r.all {
                        n(a);
                    }
                    for rule in &mut r.rules {
                        n(&mut rule.ctor);
                        e(&mut rule.rhs);
                    }
                }
            }
        }
    }
}

impl CExpr {
    /// Visit every name, level and expression index of the record.
    pub fn refs_mut(
        &mut self,
        n: &mut dyn FnMut(&mut u32),
        l: &mut dyn FnMut(&mut u32),
        e: &mut dyn FnMut(&mut u32),
    ) {
        match self {
            CExpr::BVar(_) | CExpr::NatLit(_) | CExpr::StrLit(_) => {}
            CExpr::Sort(x) => l(x),
            CExpr::Const(name, us) => {
                n(name);
                for u in us {
                    l(u);
                }
            }
            CExpr::App(f, a) => {
                e(f);
                e(a);
            }
            CExpr::Lam(b) | CExpr::ForallE(b) => {
                n(&mut b.name);
                e(&mut b.ty);
                e(&mut b.body);
            }
            CExpr::LetE(name, t, v, b, _) => {
                n(name);
                e(t);
                e(v);
                e(b);
            }
            CExpr::MData(_, x) => e(x),
            CExpr::Proj(name, _, s) => {
                n(name);
                e(s);
            }
        }
    }
}

impl CLevel {
    /// Visit every name and level index of the record.
    pub fn refs_mut(&mut self, n: &mut dyn FnMut(&mut u32), l: &mut dyn FnMut(&mut u32)) {
        match self {
            CLevel::Succ(a) => l(a),
            CLevel::Max(a, b) | CLevel::IMax(a, b) => {
                l(a);
                l(b);
            }
            CLevel::Param(x) => n(x),
        }
    }
}
