//! Record dispatch: one JSON record into the pools of a [`RecordStore`], and a
//! declaration record into kernel declarations.

use std::collections::BTreeMap;

use oxilean_kernel::{BigNat, BinderInfo, DefinitionSafety, QuotKind, ReducibilityHint};

use super::{DeclSpan, Limits, ReadStats, DECL_BUDGET_FEATURE};
use crate::convert::{parse_index, Obj};
use crate::error::{ExportError, ExportResult, Position};
use crate::json::JsonValue;
use crate::materialize::{introduced_kernel_names, materialize_decl, MatState};
use crate::model::{ExportDecl, Meta, OversizedVal};
use crate::records::{
    BinderRec, ConstRec, CtorRec, DeclRec, DefnRec, ExprRec, InductTypeRec, InductiveRec, LevelRec,
    MDataEntry, NameRec, OpaqueRec, RecordStore, RecursorRec, RuleRec, ThmRec,
};
use crate::replay::TERM_DEPTH_LIMIT;

type Map = BTreeMap<String, JsonValue>;

/// The reader state: the store being filled, the materializer state, the
/// kernel declarations not yet handed out, and the statistics.
pub(super) struct Reader {
    store: RecordStore,
    meta_seen: bool,
    mat: MatState,
    /// Build kernel declarations (off for [`super::read_records`]).
    materialize: bool,
    /// Keep the declaration records in the store.
    keep_decls: bool,
    pub(super) pending: Vec<(ExportDecl, DeclSpan)>,
    pub(super) stats: ReadStats,
}

fn placeholder_meta() -> Meta {
    Meta {
        exporter_name: String::new(),
        exporter_version: String::new(),
        lean_githash: String::new(),
        lean_version: String::new(),
        format_version: String::new(),
    }
}

/// A JSON index as a `u32` pool index.
fn idx32(v: usize, pos: Position, what: &str) -> ExportResult<u32> {
    u32::try_from(v)
        .map_err(|_| ExportError::malformed(pos, format!("{what} index out of range: {v}")))
}

impl Reader {
    pub(super) fn new(limits: Limits, materialize: bool, keep_decls: bool) -> Self {
        Self {
            store: RecordStore::new(placeholder_meta()),
            meta_seen: false,
            mat: MatState::new(limits),
            materialize,
            keep_decls,
            pending: Vec::new(),
            stats: ReadStats::default(),
        }
    }

    pub(super) fn has_meta(&self) -> bool {
        self.meta_seen
    }

    pub(super) fn finish(mut self, line_no: usize) -> ExportResult<(RecordStore, ReadStats)> {
        if !self.meta_seen {
            return Err(ExportError::malformed(
                Position::line_only(line_no.max(1)),
                "empty file: no meta record",
            ));
        }
        self.stats.materialized_nodes = self.mat.materialized_nodes;
        self.stats.max_decl_materialized = self.mat.max_decl_materialized;
        Ok((self.store, self.stats))
    }

    // --- Meta ------------------------------------------------------------

    pub(super) fn parse_meta(&mut self, value: &JsonValue, line_no: usize) -> ExportResult<()> {
        let pos = Position::line_only(line_no);
        let root = Obj::new(value, pos)?;
        let meta = Obj::new(root.get("meta")?, pos).map_err(|_| {
            ExportError::malformed(pos, "first record must be a {\"meta\": ...} object")
        })?;
        let exporter = Obj::new(meta.get("exporter")?, pos)?;
        let lean = Obj::new(meta.get("lean")?, pos)?;
        let format = Obj::new(meta.get("format")?, pos)?;
        let m = Meta {
            exporter_name: exporter.str("name")?.to_string(),
            exporter_version: exporter.str("version")?.to_string(),
            lean_githash: lean.str("githash")?.to_string(),
            lean_version: lean.str("version")?.to_string(),
            format_version: format.str("version")?.to_string(),
        };
        match m.format_major() {
            Some(3) => {
                self.store.meta = m;
                self.meta_seen = true;
                Ok(())
            }
            Some(other) => Err(ExportError::unsupported(pos, unsupported_major(other))),
            None => Err(ExportError::malformed(
                pos,
                format!("unparseable format version {:?}", m.format_version),
            )),
        }
    }

    // --- Dispatch ----------------------------------------------------------

    pub(super) fn dispatch(&mut self, value: &JsonValue, line_no: usize) -> ExportResult<()> {
        let pos = Position::line_only(line_no);
        let obj = Obj::new(value, pos)?;
        let map = value
            .as_object()
            .ok_or_else(|| ExportError::malformed(pos, "record must be a JSON object"))?;
        // A record's discriminator is the single key that is not an index tag.
        let discriminator = map
            .keys()
            .find(|k| !matches!(k.as_str(), "in" | "il" | "ie"))
            .map(String::as_str)
            .ok_or_else(|| ExportError::malformed(pos, "record has no discriminator key"))?;
        match discriminator {
            "str" | "num" => self.rec_name(map, discriminator, pos),
            "succ" | "max" | "imax" | "param" => self.rec_level(map, discriminator, pos),
            "bvar" | "sort" | "const" | "app" | "lam" | "forallE" | "letE" | "proj" | "natVal"
            | "strVal" | "mdata" => self.rec_expr(map, discriminator, pos),
            "axiom" | "def" | "thm" | "opaque" | "quot" | "inductive" => {
                self.rec_decl(&obj, discriminator, pos)
            }
            other => Err(ExportError::malformed(
                pos,
                format!("unknown record discriminator {other:?}"),
            )),
        }
    }

    /// Dense-insert precondition: the next assigned index must equal the
    /// current pool length (indices arrive in order, no gaps, no reuse).
    fn check_slot(len: usize, idx: usize, pos: Position, what: &str) -> ExportResult<()> {
        if idx == len {
            Ok(())
        } else if idx < len {
            Err(ExportError::malformed(
                pos,
                format!("duplicate {what} index {idx} (already defined)"),
            ))
        } else {
            Err(ExportError::malformed(
                pos,
                format!("non-contiguous {what} index {idx} (expected {len})"),
            ))
        }
    }

    fn index_tag(map: &Map, tag: &str, pos: Position) -> ExportResult<usize> {
        let v = map
            .get(tag)
            .ok_or_else(|| ExportError::malformed(pos, format!("missing index tag {tag:?}")))?;
        parse_index(v, pos, tag)
    }

    fn field<'m>(map: &'m Map, key: &str, pos: Position) -> ExportResult<&'m JsonValue> {
        map.get(key)
            .ok_or_else(|| ExportError::malformed(pos, format!("missing '{key}'")))
    }

    // --- Names and levels ------------------------------------------------

    fn rec_name(&mut self, map: &Map, key: &str, pos: Position) -> ExportResult<()> {
        let idx = Self::index_tag(map, "in", pos)?;
        Self::check_slot(self.store.names.len(), idx, pos, "name")?;
        let body = Obj::new(Self::field(map, key, pos)?, pos)?;
        let pre = idx32(body.index("pre")?, pos, "name")?;
        let rec = if key == "str" {
            self.stats.name_str += 1;
            NameRec::Str {
                pre,
                s: body.str("str")?.into(),
            }
        } else {
            self.stats.name_num += 1;
            NameRec::Num {
                pre,
                i: body.u64("i")?,
            }
        };
        self.store
            .push_name(rec)
            .map(|_| ())
            .map_err(|e| ExportError::malformed(pos, e))
    }

    fn level_idx(v: &JsonValue, pos: Position, key: &str) -> ExportResult<u32> {
        idx32(parse_index(v, pos, key)?, pos, "level")
    }

    fn rec_level(&mut self, map: &Map, key: &str, pos: Position) -> ExportResult<()> {
        let idx = Self::index_tag(map, "il", pos)?;
        Self::check_slot(self.store.levels.len(), idx, pos, "level")?;
        let v = Self::field(map, key, pos)?;
        let rec = match key {
            "succ" => {
                self.stats.level_succ += 1;
                LevelRec::Succ(Self::level_idx(v, pos, key)?)
            }
            "param" => {
                self.stats.level_param += 1;
                LevelRec::Param(idx32(parse_index(v, pos, key)?, pos, "name")?)
            }
            _ => {
                let arr = v.as_array().ok_or_else(|| {
                    ExportError::malformed(pos, format!("'{key}' must be a 2-array"))
                })?;
                if arr.len() != 2 {
                    return Err(ExportError::malformed(
                        pos,
                        format!("'{key}' must have exactly 2 elements"),
                    ));
                }
                let a = Self::level_idx(&arr[0], pos, key)?;
                let b = Self::level_idx(&arr[1], pos, key)?;
                if key == "max" {
                    self.stats.level_max += 1;
                    LevelRec::Max(a, b)
                } else {
                    self.stats.level_imax += 1;
                    LevelRec::IMax(a, b)
                }
            }
        };
        self.store
            .push_level(rec)
            .map_err(|e| ExportError::malformed(pos, e))?;
        self.mat.note_level(&rec);
        Ok(())
    }

    // --- Expressions -------------------------------------------------------

    fn rec_expr(&mut self, map: &Map, key: &str, pos: Position) -> ExportResult<()> {
        let idx = Self::index_tag(map, "ie", pos)?;
        Self::check_slot(self.store.exprs.len(), idx, pos, "expr")?;
        let v = Self::field(map, key, pos)?;
        let name = |o: &Obj, k: &str| -> ExportResult<u32> { idx32(o.index(k)?, pos, "name") };
        let expr = |o: &Obj, k: &str| -> ExportResult<u32> { idx32(o.index(k)?, pos, "expr") };
        let rec = match key {
            "bvar" => {
                self.stats.expr_bvar += 1;
                let n = v
                    .as_int_str()
                    .ok_or_else(|| ExportError::malformed(pos, "'bvar' must be an integer"))?;
                ExprRec::BVar(n.parse::<u32>().map_err(|_| {
                    ExportError::malformed(
                        pos,
                        format!("bvar de Bruijn index out of u32 range: {n}"),
                    )
                })?)
            }
            "sort" => {
                self.stats.expr_sort += 1;
                ExprRec::Sort(Self::level_idx(v, pos, "sort")?)
            }
            "const" => {
                self.stats.expr_const += 1;
                let o = Obj::new(v, pos)?;
                let us = o
                    .index_array("us")?
                    .into_iter()
                    .map(|u| idx32(u, pos, "level"))
                    .collect::<ExportResult<Vec<u32>>>()?;
                ExprRec::Const {
                    name: name(&o, "name")?,
                    us: us.into_boxed_slice(),
                }
            }
            "app" => {
                self.stats.expr_app += 1;
                let o = Obj::new(v, pos)?;
                ExprRec::App {
                    fun: expr(&o, "fn")?,
                    arg: expr(&o, "arg")?,
                }
            }
            "lam" | "forallE" => {
                let o = Obj::new(v, pos)?;
                let b = BinderRec {
                    name: name(&o, "name")?,
                    ty: expr(&o, "type")?,
                    body: expr(&o, "body")?,
                    info: parse_binder_info(o.str("binderInfo")?, pos)?,
                };
                if key == "lam" {
                    self.stats.expr_lam += 1;
                    ExprRec::Lam(b)
                } else {
                    self.stats.expr_forall += 1;
                    ExprRec::ForallE(b)
                }
            }
            "letE" => {
                self.stats.expr_let += 1;
                let o = Obj::new(v, pos)?;
                // `nondep` is kept (Lean's `letE` flag). Format 3.0.0 exports
                // may omit it; absent means `false`, as Lean's default.
                let nondep = match o.get_opt("nondep") {
                    None => false,
                    Some(j) => j.as_bool().ok_or_else(|| {
                        ExportError::malformed(pos, "field \"nondep\" must be a boolean")
                    })?,
                };
                ExprRec::LetE {
                    name: name(&o, "name")?,
                    ty: expr(&o, "type")?,
                    value: expr(&o, "value")?,
                    body: expr(&o, "body")?,
                    nondep,
                }
            }
            "proj" => {
                self.stats.expr_proj += 1;
                let o = Obj::new(v, pos)?;
                ExprRec::Proj {
                    type_name: name(&o, "typeName")?,
                    idx: o.u32("idx")?,
                    structure: expr(&o, "struct")?,
                }
            }
            "natVal" => {
                self.stats.expr_nat_lit += 1;
                // Per spec: natVal is a DECIMAL STRING (arbitrary precision).
                let s = v.as_str().ok_or_else(|| {
                    ExportError::malformed(pos, "'natVal' must be a decimal string")
                })?;
                let n = BigNat::from_decimal_str(s).ok_or_else(|| {
                    ExportError::malformed(pos, format!("invalid decimal natVal {s:?}"))
                })?;
                ExprRec::NatLit(Box::new(n))
            }
            "strVal" => {
                self.stats.expr_str_lit += 1;
                let s = v
                    .as_str()
                    .ok_or_else(|| ExportError::malformed(pos, "'strVal' must be a string"))?;
                ExprRec::StrLit(s.into())
            }
            _ => {
                self.stats.expr_mdata += 1;
                let o = Obj::new(v, pos)?;
                ExprRec::MData {
                    data: parse_mdata(o.get("data")?, pos)?,
                    expr: expr(&o, "expr")?,
                }
            }
        };
        self.store
            .push_expr(rec)
            .map_err(|e| ExportError::malformed(pos, e))?;
        if let Some(rec) = self.store.exprs.last() {
            self.mat.note_expr(rec);
        }
        Ok(())
    }

    // --- Declarations ------------------------------------------------------

    fn rec_decl(&mut self, obj: &Obj, key: &str, pos: Position) -> ExportResult<()> {
        let recs = match key {
            "axiom" => {
                let o = Obj::new(obj.get("axiom")?, pos)?;
                vec![DeclRec::Axiom {
                    common: self.read_common(&o, pos)?,
                    is_unsafe: o.bool("isUnsafe")?,
                }]
            }
            "quot" => {
                let o = Obj::new(obj.get("quot")?, pos)?;
                vec![DeclRec::Quot {
                    common: self.read_common(&o, pos)?,
                    kind: parse_quot_kind(o.str("kind")?, pos)?,
                }]
            }
            "def" | "thm" | "opaque" => {
                let mut out = Vec::new();
                for m in Self::decl_members(obj, key, pos)? {
                    out.push(self.read_member(&m, key, pos)?);
                }
                out
            }
            _ => vec![DeclRec::Inductive(self.read_inductive(obj, pos)?)],
        };
        for r in &recs {
            match r {
                DeclRec::Axiom { .. } => self.stats.decl_axiom += 1,
                DeclRec::Quot { .. } => self.stats.decl_quot += 1,
                DeclRec::Defn(_) => self.stats.decl_def += 1,
                DeclRec::Thm(_) => self.stats.decl_thm += 1,
                DeclRec::Opaque(_) => self.stats.decl_opaque += 1,
                DeclRec::Inductive(_) => self.stats.decl_inductive += 1,
            }
        }
        let first = self.store.decls.len();
        let len = recs.len();
        for r in recs {
            self.store
                .push_decl(r)
                .map_err(|e| ExportError::malformed(pos, e))?;
        }
        if self.materialize {
            self.materialize_record(first, len, pos)?;
        }
        if !self.keep_decls {
            self.store.truncate_decls(first);
        }
        Ok(())
    }

    /// Build the kernel declarations of the records `first..first + len`.
    ///
    /// C22 recovery: a record whose kernel trees exceed the per-declaration
    /// budget, or hold a term deeper than the checking thread allows, becomes
    /// one NAMED [`ExportDecl::Oversized`] naming every constant it would
    /// have introduced (read from the name pool, no expression built).
    fn materialize_record(&mut self, first: usize, len: usize, pos: Position) -> ExportResult<()> {
        let mut built = Vec::with_capacity(len);
        let mut failure = None;
        for i in first..first + len {
            let rec = self
                .store
                .decls
                .get(i)
                .ok_or_else(|| ExportError::internal(pos, "declaration record missing"))?;
            match materialize_decl(&self.store, &mut self.mat, rec, pos) {
                Ok(d) => built.push((d, DeclSpan { first: i, len: 1 })),
                Err(ExportError::Unsupported { feature, .. })
                    if feature == DECL_BUDGET_FEATURE || feature == TERM_DEPTH_LIMIT =>
                {
                    failure = Some(feature);
                    break;
                }
                Err(e) => return Err(e),
            }
        }
        match failure {
            None => self.pending.extend(built),
            Some(feature) => {
                let mut names = Vec::new();
                for rec in self.store.decls.get(first..first + len).unwrap_or_default() {
                    names.extend(introduced_kernel_names(&self.store, rec, pos)?);
                }
                self.pending.push((
                    ExportDecl::Oversized(OversizedVal { names, feature }),
                    DeclSpan { first, len },
                ));
                self.stats.decl_oversized += 1;
            }
        }
        Ok(())
    }

    /// `def`/`thm`/`opaque` payloads are either a single object (v3.1.0) or a
    /// single/multi element array (v3.0.0 mutual group). An array without an
    /// element declares nothing and is refused: Lean's kernel refuses a mutual
    /// definition without a definition (`src/kernel/environment.cpp:233` of Lean
    /// 4.37), and has no theorem and no opaque constant that is none.
    fn decl_members<'a>(obj: &Obj<'a>, key: &str, pos: Position) -> ExportResult<Vec<Obj<'a>>> {
        let payload = obj.get(key)?;
        match payload {
            JsonValue::Array(items) if items.is_empty() => Err(ExportError::malformed(
                pos,
                format!("invalid empty mutual group: '{key}' declares nothing"),
            )),
            JsonValue::Array(items) => items.iter().map(|v| Obj::new(v, pos)).collect(),
            JsonValue::Object(_) => Ok(vec![Obj::new(payload, pos)?]),
            _ => Err(ExportError::malformed(
                pos,
                format!("'{key}' must be an object or array of objects"),
            )),
        }
    }

    fn name_ref(&self, idx: usize, pos: Position) -> ExportResult<u32> {
        if idx < self.store.names.len() {
            idx32(idx, pos, "name")
        } else {
            Err(ExportError::malformed(
                pos,
                format!("name index {idx} not yet defined"),
            ))
        }
    }

    fn expr_ref(&self, idx: usize, pos: Position) -> ExportResult<u32> {
        if idx < self.store.exprs.len() {
            idx32(idx, pos, "expr")
        } else {
            Err(ExportError::malformed(
                pos,
                format!("expr index {idx} not yet defined"),
            ))
        }
    }

    fn names_field(&self, o: &Obj, key: &str, pos: Position) -> ExportResult<Box<[u32]>> {
        o.index_array(key)?
            .into_iter()
            .map(|n| self.name_ref(n, pos))
            .collect::<ExportResult<Vec<u32>>>()
            .map(Vec::into_boxed_slice)
    }

    /// The `name` / `levelParams` / `type` triple.
    fn read_common(&self, o: &Obj, pos: Position) -> ExportResult<ConstRec> {
        Ok(ConstRec {
            name: self.name_ref(o.index("name")?, pos)?,
            level_params: self.names_field(o, "levelParams", pos)?,
            ty: self.expr_ref(o.index("type")?, pos)?,
        })
    }

    fn read_member(&self, o: &Obj, key: &str, pos: Position) -> ExportResult<DeclRec> {
        let common = self.read_common(o, pos)?;
        let value = self.expr_ref(o.index("value")?, pos)?;
        Ok(match key {
            "def" => DeclRec::Defn(DefnRec {
                common,
                value,
                hints: parse_hints(o.get("hints")?, pos)?,
                safety: parse_safety(o.str("safety")?, pos)?,
                all: self.names_field(o, "all", pos)?,
            }),
            "thm" => DeclRec::Thm(ThmRec {
                common,
                value,
                all: self.names_field(o, "all", pos)?,
            }),
            _ => DeclRec::Opaque(OpaqueRec {
                common,
                value,
                is_unsafe: o.bool("isUnsafe")?,
                all: self.names_field(o, "all", pos)?,
            }),
        })
    }

    fn read_inductive(&self, obj: &Obj, pos: Position) -> ExportResult<InductiveRec> {
        let o = Obj::new(obj.get("inductive")?, pos)?;
        // v3.1.0 keys: types/ctors/recs. v3.0.0 keys:
        // inductiveVals/constructorVals/recursorVals. Accept both.
        let (types_key, ctors_key, recs_key) = if o.get_opt("types").is_some() {
            ("types", "ctors", "recs")
        } else {
            ("inductiveVals", "constructorVals", "recursorVals")
        };
        let mut types = Vec::new();
        for t in o.array(types_key)? {
            let t = Obj::new(t, pos)?;
            types.push(InductTypeRec {
                common: self.read_common(&t, pos)?,
                num_params: t.u32("numParams")?,
                num_indices: t.u32("numIndices")?,
                all: self.names_field(&t, "all", pos)?,
                ctors: self.names_field(&t, "ctors", pos)?,
                num_nested: t.u32("numNested")?,
                is_rec: t.bool("isRec")?,
                is_reflexive: t.bool("isReflexive")?,
                is_unsafe: t.bool("isUnsafe")?,
            });
        }
        let mut ctors = Vec::new();
        for c in o.array(ctors_key)? {
            let c = Obj::new(c, pos)?;
            ctors.push(CtorRec {
                common: self.read_common(&c, pos)?,
                induct: self.name_ref(c.index("induct")?, pos)?,
                cidx: c.u32("cidx")?,
                num_params: c.u32("numParams")?,
                num_fields: c.u32("numFields")?,
                is_unsafe: c.bool("isUnsafe")?,
            });
        }
        let mut recs = Vec::new();
        for r in o.array(recs_key)? {
            let r = Obj::new(r, pos)?;
            let common = self.read_common(&r, pos)?;
            let all = self.names_field(&r, "all", pos)?;
            let mut rules = Vec::new();
            for rule in r.array("rules")? {
                let rule = Obj::new(rule, pos)?;
                rules.push(RuleRec {
                    ctor: self.name_ref(rule.index("ctor")?, pos)?,
                    nfields: rule.u32("nfields")?,
                    rhs: self.expr_ref(rule.index("rhs")?, pos)?,
                });
            }
            recs.push(RecursorRec {
                common,
                all,
                num_params: r.u32("numParams")?,
                num_indices: r.u32("numIndices")?,
                num_motives: r.u32("numMotives")?,
                num_minors: r.u32("numMinors")?,
                rules,
                k: r.bool("k")?,
                is_unsafe: r.bool("isUnsafe")?,
            });
        }
        Ok(InductiveRec { types, ctors, recs })
    }
}

/// The payload of an `mdata` record: a JSON object of strings (see
/// [`MDataEntry`]).
fn parse_mdata(v: &JsonValue, pos: Position) -> ExportResult<Box<[MDataEntry]>> {
    let map = v
        .as_object()
        .ok_or_else(|| ExportError::malformed(pos, "'mdata.data' must be an object"))?;
    let mut out = Vec::with_capacity(map.len());
    for (k, val) in map {
        let s = val.as_str().ok_or_else(|| {
            ExportError::malformed(pos, format!("mdata value of {k:?} must be a string"))
        })?;
        out.push(MDataEntry {
            key: k.as_str().into(),
            value: s.into(),
        });
    }
    Ok(out.into_boxed_slice())
}

/// A named-feature string for an unsupported major format version.
fn unsupported_major(major: u32) -> &'static str {
    match major {
        0..=2 => "legacy text-format lean4export (pre-3.x)",
        _ => "future NDJSON format major version (>3)",
    }
}

/// Parse a `binderInfo` string.
fn parse_binder_info(s: &str, pos: Position) -> ExportResult<BinderInfo> {
    match s {
        "default" => Ok(BinderInfo::Default),
        "implicit" => Ok(BinderInfo::Implicit),
        "strictImplicit" => Ok(BinderInfo::StrictImplicit),
        "instImplicit" => Ok(BinderInfo::InstImplicit),
        other => Err(ExportError::malformed(
            pos,
            format!("unknown binderInfo {other:?}"),
        )),
    }
}

/// Parse the `hints` field of a definition (string `"opaque"`/`"abbrev"` or
/// `{"regular": <height>}`).
fn parse_hints(v: &JsonValue, pos: Position) -> ExportResult<ReducibilityHint> {
    match v {
        JsonValue::Str(s) if s == "opaque" => Ok(ReducibilityHint::Opaque),
        JsonValue::Str(s) if s == "abbrev" => Ok(ReducibilityHint::Abbrev),
        JsonValue::Str(other) => Err(ExportError::malformed(
            pos,
            format!("unknown hints string {other:?}"),
        )),
        JsonValue::Object(m) => {
            let height = m
                .get("regular")
                .ok_or_else(|| ExportError::malformed(pos, "hints object must have 'regular'"))?;
            let h = parse_index(height, pos, "regular")?;
            let h = u32::try_from(h).map_err(|_| {
                ExportError::malformed(pos, format!("regular hint height out of u32 range: {h}"))
            })?;
            Ok(ReducibilityHint::Regular(h))
        }
        _ => Err(ExportError::malformed(
            pos,
            "hints must be a string or object",
        )),
    }
}

/// Parse a `safety` string.
fn parse_safety(s: &str, pos: Position) -> ExportResult<DefinitionSafety> {
    match s {
        "safe" => Ok(DefinitionSafety::Safe),
        "unsafe" => Ok(DefinitionSafety::Unsafe),
        "partial" => Ok(DefinitionSafety::Partial),
        other => Err(ExportError::malformed(
            pos,
            format!("unknown safety {other:?}"),
        )),
    }
}

/// Parse a quotient `kind` string.
fn parse_quot_kind(s: &str, pos: Position) -> ExportResult<QuotKind> {
    match s {
        "type" => Ok(QuotKind::Type),
        "ctor" => Ok(QuotKind::Mk),
        "lift" => Ok(QuotKind::Lift),
        "ind" => Ok(QuotKind::Ind),
        other => Err(ExportError::malformed(
            pos,
            format!("unknown quot kind {other:?}"),
        )),
    }
}
