//! One module file of a cache: the records and table rows of a module, copied
//! from the dump's spaces into the module's own pools ([`build_module`]), the
//! declaration records as the kernel holds them ([`kernel_cdecl`]) and as a
//! module's own copy of a constant another module owns ([`copy_cdecl`]).
//! Part of the builder ([`super`]).

use std::collections::{HashMap, HashSet};

use oxilean_export::records::DeclRec;
use oxilean_export::RecordStore;
use oxilean_kernel::{ConstantInfo, Name};

use crate::cache::format::{
    c_decl, encode, CConst, CCtor, CDecl, CHints, CInductType, CQuotKind, CRecursor, CRule, CSafety,
};
use crate::cache::module::{
    CComp, CImport, ConstEntry, DeclEntry, Holder, ModuleBody, ModuleHead, OverrideRec, RecordLoc,
    VisEntry, SAME_AS_EXPORTED, SAME_AS_PRIVATE,
};
use crate::cache::pools::{CopyMemo, LocalPools};
use crate::error::{LibraryError, LibraryResult};
use crate::tables::common::ConstKind;
use crate::tables::extra::{ConstantCopyRec, HintsRec, SafetyRec};
use crate::tables::refs::NameRole;
use crate::tables::types::{ConstantRec, VisibilityRec};
use crate::tables::{TableId, TableSet, TableVisitor};

use super::Replayed;

/// Copies table references from a dump space into a module's pools.
pub(super) struct CopyRefs<'a> {
    pub(super) pools: &'a mut LocalPools,
    pub(super) src: &'a RecordStore,
    pub(super) memo: &'a mut CopyMemo,
    pub(super) error: Option<LibraryError>,
}

impl TableVisitor for CopyRefs<'_> {
    fn record(&mut self, _table: TableId, _module: Option<u32>) {}
    fn name(&mut self, _table: TableId, idx: &mut u32, _role: NameRole) {
        match self.pools.name_from(self.src, self.memo, *idx) {
            Ok(i) => *idx = i,
            Err(e) => {
                self.error.get_or_insert(e);
            }
        }
    }
    fn expr(&mut self, _table: TableId, idx: &mut u32) {
        match self.pools.expr_from(self.src, self.memo, *idx) {
            Ok(i) => *idx = i,
            Err(e) => {
                self.error.get_or_insert(e);
            }
        }
    }
}

/// A module's tables at the three levels, encoded.
pub(super) struct EncodedLevels {
    pub(super) private: Vec<u8>,
    pub(super) exported: Vec<u8>,
    pub(super) exported_same: Vec<u16>,
    pub(super) server: Vec<u8>,
    pub(super) server_same: Vec<(u16, u8)>,
}

/// Encode a module's three levels of tables, storing a table equal at two
/// levels once (gatekeeper GK-19 (a), GK-9): an exported table equal to the
/// private one is emptied in the exported set and listed in
/// `exported_same`; a server table equal to the private one, or else to the
/// exported one, is emptied in the server set and listed in `server_same`
/// with the level it is stored at.
pub(super) fn encode_levels(
    p: &TableSet,
    mut e: TableSet,
    mut s: TableSet,
) -> LibraryResult<EncodedLevels> {
    let id_of = |k: usize| u16::try_from(k).map_err(|_| LibraryError::Invalid("table id".into()));
    let mut server_same = Vec::new();
    let vs_private = p.diff_by_table(&s);
    let vs_exported = e.diff_by_table(&s);
    for (k, ((id, n, d, _), (_, n2, d2, _))) in vs_private.into_iter().zip(vs_exported).enumerate()
    {
        if n > 0 && d == 0 {
            server_same.push((id_of(k)?, SAME_AS_PRIVATE));
            s.clear_table(id);
        } else if n2 > 0 && d2 == 0 {
            server_same.push((id_of(k)?, SAME_AS_EXPORTED));
            s.clear_table(id);
        }
    }
    let mut exported_same = Vec::new();
    for (k, (id, n, d, _)) in p.diff_by_table(&e).into_iter().enumerate() {
        if n > 0 && d == 0 {
            exported_same.push(id_of(k)?);
            e.clear_table(id);
        }
    }
    Ok(EncodedLevels {
        private: encode(p)?,
        exported: encode(&e)?,
        exported_same,
        server: encode(&s)?,
        server_same,
    })
}

pub(super) fn copy_tables(
    pools: &mut LocalPools,
    src: &RecordStore,
    memo: &mut CopyMemo,
    mut tables: TableSet,
) -> LibraryResult<TableSet> {
    let mut v = CopyRefs {
        pools,
        src,
        memo,
        error: None,
    };
    tables.visit_refs(&mut v);
    if let Some(e) = v.error {
        return Err(e);
    }
    Ok(tables)
}

/// The record of a constant as the kernel installed it, in a module's pools.
pub(super) fn kernel_cdecl(pools: &mut LocalPools, ci: &ConstantInfo) -> LibraryResult<CDecl> {
    fn common(p: &mut LocalPools, c: &oxilean_kernel::ConstantVal) -> LibraryResult<CConst> {
        Ok(CConst {
            name: p.kernel_name(&c.name)?,
            level_params: c
                .level_params
                .iter()
                .map(|n| p.kernel_name(n))
                .collect::<LibraryResult<_>>()?,
            ty: p.kernel_expr(&c.ty)?,
        })
    }
    fn names(p: &mut LocalPools, ns: &[Name]) -> LibraryResult<Vec<u32>> {
        ns.iter().map(|n| p.kernel_name(n)).collect()
    }
    let hints = |h: oxilean_kernel::ReducibilityHint| match h {
        oxilean_kernel::ReducibilityHint::Opaque => CHints::Opaque,
        oxilean_kernel::ReducibilityHint::Abbrev => CHints::Abbrev,
        oxilean_kernel::ReducibilityHint::Regular(k) => CHints::Regular(k),
    };
    let safety = |s: oxilean_kernel::DefinitionSafety| match s {
        oxilean_kernel::DefinitionSafety::Safe => CSafety::Safe,
        oxilean_kernel::DefinitionSafety::Unsafe => CSafety::Unsafe,
        oxilean_kernel::DefinitionSafety::Partial => CSafety::Partial,
    };
    Ok(match ci {
        ConstantInfo::Axiom(v) => CDecl::Axiom(common(pools, &v.common)?, v.is_unsafe),
        ConstantInfo::Definition(v) => CDecl::Defn(
            common(pools, &v.common)?,
            pools.kernel_expr(&v.value)?,
            hints(v.hints),
            safety(v.safety),
            names(pools, &v.all)?,
        ),
        ConstantInfo::Theorem(v) => CDecl::Thm(
            common(pools, &v.common)?,
            pools.kernel_expr(&v.value)?,
            names(pools, &v.all)?,
        ),
        ConstantInfo::Opaque(v) => CDecl::Opaque(
            common(pools, &v.common)?,
            pools.kernel_expr(&v.value)?,
            names(pools, &v.all)?,
            v.is_unsafe,
        ),
        ConstantInfo::Quotient(v) => {
            let kind = match v.kind {
                oxilean_kernel::QuotKind::Type => CQuotKind::Type,
                oxilean_kernel::QuotKind::Mk => CQuotKind::Ctor,
                oxilean_kernel::QuotKind::Lift => CQuotKind::Lift,
                oxilean_kernel::QuotKind::Ind => CQuotKind::Ind,
            };
            CDecl::Quot(common(pools, &v.common)?, kind)
        }
        ConstantInfo::Inductive(v) => CDecl::Inductive(
            vec![CInductType {
                common: common(pools, &v.common)?,
                num_params: v.num_params,
                num_indices: v.num_indices,
                all: names(pools, &v.all)?,
                ctors: names(pools, &v.ctors)?,
                num_nested: v.num_nested,
                is_rec: v.is_rec,
                is_reflexive: v.is_reflexive,
                is_unsafe: v.is_unsafe,
            }],
            Vec::new(),
            Vec::new(),
        ),
        ConstantInfo::Constructor(v) => CDecl::Inductive(
            Vec::new(),
            vec![CCtor {
                common: common(pools, &v.common)?,
                induct: pools.kernel_name(&v.induct)?,
                cidx: v.cidx,
                num_params: v.num_params,
                num_fields: v.num_fields,
                is_unsafe: v.is_unsafe,
            }],
            Vec::new(),
        ),
        ConstantInfo::Recursor(v) => {
            let mut rules = Vec::with_capacity(v.rules.len());
            for r in &v.rules {
                rules.push(CRule {
                    ctor: pools.kernel_name(&r.ctor)?,
                    nfields: r.nfields,
                    rhs: pools.kernel_expr(&r.rhs)?,
                });
            }
            CDecl::Inductive(
                Vec::new(),
                Vec::new(),
                vec![CRecursor {
                    common: common(pools, &v.common)?,
                    all: names(pools, &v.all)?,
                    num_params: v.num_params,
                    num_indices: v.num_indices,
                    num_motives: v.num_motives,
                    num_minors: v.num_minors,
                    rules,
                    k: v.k,
                    is_unsafe: v.is_unsafe,
                }],
            )
        }
    })
}

/// Everything one module file is made from.
pub(super) struct ModuleInput<'a> {
    pub(super) env_idx: u32,
    pub(super) module: Vec<CComp>,
    pub(super) is_module: bool,
    pub(super) imports: Vec<CImport>,
    pub(super) rows: Vec<&'a ConstantRec>,
    pub(super) vis: &'a HashMap<(u32, u32), &'a VisibilityRec>,
    pub(super) holders: &'a HashMap<Name, (RecordLoc, bool)>,
    /// A layered build: the constants of the bases' private exports.
    pub(super) base_declared: Option<&'a HashSet<Name>>,
    pub(super) records: Vec<usize>,
    pub(super) tables: LevelTables,
}

/// The exported and server pool spaces of the dump.
#[derive(Clone, Copy)]
pub(super) struct Spaces<'a> {
    pub(super) estore: &'a RecordStore,
    pub(super) sstore: &'a RecordStore,
}

/// The tables of the three levels (of the dump, or of one module).
#[derive(Default)]
pub(super) struct LevelTables {
    pub(super) private: TableSet,
    pub(super) exported: TableSet,
    pub(super) server: TableSet,
}

/// `isUnsafe` of the axiom a module's own copy would become at the exported
/// level ([`crate::exported::PrivateShape::unsafe_as_axiom`]), from the
/// `constant_copy` row itself: the shape of a row whose record a base holds.
pub(super) fn copy_unsafe_as_axiom(row: &ConstantCopyRec) -> bool {
    match row.kind {
        ConstKind::Defn => row.safety.is_some_and(|s| !matches!(s, SafetyRec::Safe)),
        ConstKind::Opaque => row.is_unsafe.unwrap_or(false),
        _ => false,
    }
}

pub(super) fn build_module(
    input: ModuleInput<'_>,
    replayed: &Replayed,
    spaces: Spaces<'_>,
) -> LibraryResult<(ModuleHead, ModuleBody)> {
    let pstore = &replayed.store;
    let mut pools = LocalPools::new();
    let mut memo_p = CopyMemo::default();
    let mut memo_e = CopyMemo::default();
    let mut memo_s = CopyMemo::default();
    // Declaration records.
    let mut decls: Vec<DeclEntry> = Vec::with_capacity(input.records.len());
    let mut decl_recs: Vec<CDecl> = Vec::with_capacity(input.records.len());
    let mut slot_of_name: HashMap<u32, u32> = HashMap::new();
    let mut overrides: Vec<OverrideRec> = Vec::new();
    for &k in &input.records {
        let rec: &DeclRec = &pstore.decls[k];
        let mut c = c_decl(rec);
        let (mut ns, mut es) = (Vec::new(), Vec::new());
        c.refs_mut(&mut |n| ns.push(*n), &mut |e| es.push(*e));
        let mut nmap = HashMap::new();
        for n in ns {
            nmap.insert(n, pools.name_from(pstore, &mut memo_p, n)?);
        }
        let mut emap = HashMap::new();
        for e in es {
            emap.insert(e, pools.expr_from(pstore, &mut memo_p, e)?);
        }
        c.refs_mut(
            &mut |n| *n = nmap.get(n).copied().unwrap_or(u32::MAX),
            &mut |e| *e = emap.get(e).copied().unwrap_or(u32::MAX),
        );
        let slot = u32::try_from(decls.len())
            .map_err(|_| LibraryError::Invalid("too many declarations".into()))?;
        let mut names = Vec::new();
        let mut props = Vec::new();
        for n in rec.introduced_names() {
            let local = pools.name_from(pstore, &mut memo_p, n)?;
            names.push(local);
            slot_of_name.insert(local, slot);
            let kn = pstore
                .kernel_name(n)
                .ok_or_else(|| LibraryError::Invalid(format!("name index {n} out of range")))?;
            if let Some(ci) = replayed.overrides.get(kn) {
                let decl = kernel_cdecl(&mut pools, ci)?;
                overrides.push(OverrideRec { name: local, decl });
            }
            // The installed `is_prop` of each inductive type, in the record's order.
            if let Some(ConstantInfo::Inductive(v)) = replayed.env.find(kn) {
                props.push(v.is_prop);
            }
        }
        decls.push(DeclEntry {
            seq: u32::try_from(k).map_err(|_| LibraryError::Invalid("too many records".into()))?,
            names,
            props,
        });
        decl_recs.push(c);
    }
    // Constant rows with visibility.
    let mut consts = Vec::with_capacity(input.rows.len());
    for r in &input.rows {
        let name = pools.name_from(pstore, &mut memo_p, r.name.0)?;
        let kn = pstore
            .kernel_name(r.name.0)
            .ok_or_else(|| LibraryError::Invalid(format!("name index {}", r.name.0)))?;
        let (holder, unsafe_as_axiom) = match (r.excluded, input.holders.get(kn)) {
            (Some(_), _) => (Holder::Excluded, false),
            (None, Some(&(loc, u))) => (Holder::Record(loc), u),
            // a name a base owns: served from this module's own copy, whose
            // shape is set where the copy is attached
            (None, None) if input.base_declared.is_some_and(|d| d.contains(kn)) => {
                (Holder::Base, false)
            }
            (None, None) => {
                return Err(LibraryError::Invalid(format!(
                    "constant row {} of module {}: {kn} has no declaration record",
                    r.pos, input.env_idx
                )))
            }
        };
        let decl = match holder {
            Holder::Record(loc) if loc.env_idx == input.env_idx => Some(loc.slot),
            _ => None,
        };
        if decl.is_some() != (r.first && r.excluded.is_none()) {
            return Err(LibraryError::Invalid(format!(
                "constant row {} of module {}: {kn}: the record is {} but the row says first = {}",
                r.pos,
                input.env_idx,
                if decl.is_some() { "here" } else { "elsewhere" },
                r.first
            )));
        }
        if let Some(slot) = decl {
            if slot_of_name.get(&name) != Some(&slot) {
                return Err(LibraryError::Invalid(format!(
                    "{kn}: declaration slot mismatch"
                )));
            }
        }
        let vis = input.vis.get(&(r.module.0, r.pos)).map(|v| VisEntry {
            visible: v.visible,
            value: v.value,
            exported_kind: v.exported_kind,
        });
        consts.push(ConstEntry {
            name,
            pos: r.pos,
            kind: r.kind,
            first: r.first,
            excluded: r.excluded,
            decl,
            vis,
            unsafe_as_axiom,
            holder,
            copy: None,
        });
    }
    let tp = copy_tables(&mut pools, pstore, &mut memo_p, input.tables.private)?;
    // Each module's own copy of a constant with rows in several modules
    // (GK-6 (2)): the private `constant_copy` rows, already in the pools.
    let mut copies: Vec<CDecl> = Vec::with_capacity(tp.constant_copy.len());
    for row in &tp.constant_copy {
        let k = u32::try_from(copies.len())
            .map_err(|_| LibraryError::Invalid("too many copies".into()))?;
        let entry = consts
            .iter_mut()
            .find(|c| c.pos == row.pos)
            .ok_or_else(|| {
                LibraryError::Invalid(format!(
                    "constant_copy row {} of module {}: no constant row",
                    row.pos, input.env_idx
                ))
            })?;
        if entry.name != row.name.0 || entry.copy.is_some() {
            return Err(LibraryError::Invalid(format!(
                "constant_copy row {} of module {}: name or position mismatch",
                row.pos, input.env_idx
            )));
        }
        entry.copy = Some(k);
        if entry.holder.in_base() {
            entry.unsafe_as_axiom = copy_unsafe_as_axiom(row);
        }
        copies.push(copy_cdecl(row, input.env_idx)?);
    }
    // A row whose record another module or a base holds must have its own copy.
    for c in &consts {
        let elsewhere = match c.holder {
            Holder::Record(h) if h.env_idx != input.env_idx => {
                Some(format!("module {}", h.env_idx))
            }
            Holder::Base => Some("a base library".to_string()),
            Holder::Record(_) | Holder::Excluded => None,
        };
        if let (Some(place), None) = (elsewhere, c.copy) {
            return Err(LibraryError::Invalid(format!(
                "constant row {} of module {}: its record is in {place} and it has no copy",
                c.pos, input.env_idx
            )));
        }
    }
    let te = copy_tables(
        &mut pools,
        spaces.estore,
        &mut memo_e,
        input.tables.exported,
    )?;
    let ts = copy_tables(&mut pools, spaces.sstore, &mut memo_s, input.tables.server)?;
    let enc = encode_levels(&tp, te, ts)?;
    // Body: each record encoded on its own.
    let mut expr_offsets = Vec::with_capacity(pools.exprs.len() + 1);
    let mut expr_bytes = Vec::new();
    for e in &pools.exprs {
        expr_offsets.push(offset(expr_bytes.len())?);
        expr_bytes.extend_from_slice(&encode(e)?);
    }
    expr_offsets.push(offset(expr_bytes.len())?);
    let mut decl_offsets = Vec::with_capacity(decl_recs.len() + 1);
    let mut decl_bytes = Vec::new();
    for d in &decl_recs {
        decl_offsets.push(offset(decl_bytes.len())?);
        decl_bytes.extend_from_slice(&encode(d)?);
    }
    decl_offsets.push(offset(decl_bytes.len())?);
    let head = ModuleHead {
        module: input.module,
        env_idx: input.env_idx,
        is_module: input.is_module,
        imports: input.imports,
        names: pools.names.clone(),
        levels: pools.levels.clone(),
        expr_count: u32::try_from(pools.exprs.len())
            .map_err(|_| LibraryError::Invalid("expr pool".into()))?,
        decls,
        consts,
        override_count: u32::try_from(overrides.len())
            .map_err(|_| LibraryError::Invalid("overrides".into()))?,
    };
    let body = ModuleBody {
        expr_offsets,
        expr_bytes,
        decl_offsets,
        decl_bytes,
        overrides,
        tables_private: enc.private,
        tables_exported: enc.exported,
        exported_same: enc.exported_same,
        tables_server: enc.server,
        server_same: enc.server_same,
        copies,
    };
    Ok((head, body))
}

/// The one-constant record of a `constant_copy` row (module pools).
pub(crate) fn copy_cdecl(row: &ConstantCopyRec, env_idx: u32) -> LibraryResult<CDecl> {
    let bad = |what: &str| {
        LibraryError::Invalid(format!(
            "constant_copy row {} of module {env_idx}: {what}",
            row.pos
        ))
    };
    let common = CConst {
        name: row.name.0,
        level_params: row.level_params.iter().map(|n| n.0).collect(),
        ty: row.ty.0,
    };
    let all = || -> LibraryResult<Vec<u32>> {
        Ok(row
            .all
            .as_ref()
            .ok_or_else(|| bad("no `all`"))?
            .iter()
            .map(|c| c.0)
            .collect())
    };
    let value = || row.value.map(|v| v.0).ok_or_else(|| bad("no value"));
    Ok(match row.kind {
        ConstKind::Axiom => CDecl::Axiom(common, row.is_unsafe.ok_or_else(|| bad("no isUnsafe"))?),
        ConstKind::Thm => CDecl::Thm(common, value()?, all()?),
        ConstKind::Defn => CDecl::Defn(
            common,
            value()?,
            match row.hints.as_ref().ok_or_else(|| bad("no hints"))? {
                HintsRec::Opaque => CHints::Opaque,
                HintsRec::Abbrev => CHints::Abbrev,
                HintsRec::Regular(h) => CHints::Regular(*h),
            },
            match row.safety.ok_or_else(|| bad("no safety"))? {
                SafetyRec::Safe => CSafety::Safe,
                SafetyRec::Unsafe => CSafety::Unsafe,
                SafetyRec::Partial => CSafety::Partial,
            },
            all()?,
        ),
        ConstKind::Opaque => CDecl::Opaque(
            common,
            value()?,
            all()?,
            row.is_unsafe.ok_or_else(|| bad("no isUnsafe"))?,
        ),
        k => return Err(bad(&format!("a copy of kind {k:?}"))),
    })
}

pub(super) fn offset(n: usize) -> LibraryResult<u32> {
    u32::try_from(n).map_err(|_| LibraryError::Invalid("a module body over 4 GiB".into()))
}
