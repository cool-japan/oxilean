//! Validation of a module file when a [`super::HeaderBase`] is built
//! (wave E1, decision K2.b, "Failures").
//!
//! Lean loads the `.olean` files of an import eagerly, so its
//! `Environment.find?` cannot fail later. The cache is decoded lazily, so the
//! layered environment validates every module part it loads when the base is
//! built: the body is decompressed and every check the decoder would run is
//! run, except building kernel terms. A failure here is an error of the
//! base's construction; what is left for the lazy decoding is a defect of the
//! decoder, which the base latches ([`super::HeaderBase::storage_failure`]).
//!
//! The checks are those of `oxilean_export::RecordStore` (`push_name`,
//! `push_level`, `push_expr`, `push_decl`: index 0 of the name and level
//! pools, references only to smaller indices of the same pool and to
//! existing entries of another pool) and of the cache's decoder
//! (`cache/module.rs`: every record slice inside its section, every record
//! decodable to its end, an override on a constant of a declaration record
//! of the module, one constant per override), on the cache's own record
//! forms ([`CExpr`], [`CDecl`]): no kernel term and no export record is
//! built. The table records of the body are not constants and are not read.

use std::cell::Cell;
use std::collections::HashMap;

use crate::cache::format::{decode, CDecl, CExpr, CLevel, CName};
use crate::cache::module::{ModuleBody, ModuleFile, ModuleHead};
use crate::error::{LibraryError, LibraryResult};

/// What a validation read.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Validated {
    /// Name records checked.
    pub names: u64,
    /// Level records checked.
    pub levels: u64,
    /// Expression records decoded and checked.
    pub exprs: u64,
    /// Declaration records decoded and checked.
    pub decls: u64,
    /// Copies (a module's own copy of a constant several modules declare).
    pub copies: u64,
    /// Kernel overrides.
    pub overrides: u64,
}

/// The facts of a head the body is checked against.
struct HeadFacts {
    /// Name indices `0..=names` exist.
    names: u32,
    /// Level indices `0..=levels` exist.
    levels: u32,
    /// Expression indices `0..exprs` exist.
    exprs: u32,
    /// Declaration slots `0..decls` exist.
    decls: u32,
    /// The largest copy index a constant row names.
    max_copy: Option<u32>,
    /// The declaration slot of every name a declaration record introduces
    /// (only collected when the module has overrides).
    decl_of_name: HashMap<u32, u32>,
}

fn invalid(label: &str, what: impl std::fmt::Display) -> LibraryError {
    LibraryError::Invalid(format!("{label}: {what}"))
}

fn pool_len(len: usize, label: &str, what: &str) -> LibraryResult<u32> {
    u32::try_from(len).map_err(|_| invalid(label, format!("{what} pool exceeds u32 indices")))
}

/// The head's own records: names, levels, declaration and constant rows.
fn validate_head(head: &ModuleHead, label: &str) -> LibraryResult<HeadFacts> {
    let names = pool_len(head.names.len(), label, "name")?;
    let levels = pool_len(head.levels.len(), label, "level")?;
    let decls = pool_len(head.decls.len(), label, "declaration")?;
    // `RecordStore::push_name`: the prefix of name `k + 1` has a smaller index.
    for (k, n) in head.names.iter().enumerate() {
        let (CName::Str(p, _) | CName::Num(p, _)) = n;
        if *p as usize > k {
            return Err(invalid(
                label,
                format!("name {}: prefix {p} not before it", k + 1),
            ));
        }
    }
    // `RecordStore::push_level`: a level's levels have smaller indices, its
    // parameter name exists.
    for (k, l) in head.levels.iter().enumerate() {
        let own = k + 1;
        let (below, name) = match *l {
            CLevel::Succ(a) => ((a as usize) < own, None),
            CLevel::Max(a, b) | CLevel::IMax(a, b) => {
                ((a as usize) < own && (b as usize) < own, None)
            }
            CLevel::Param(n) => (true, Some(n)),
        };
        if !below {
            return Err(invalid(
                label,
                format!("level {own}: a level index that is not before it"),
            ));
        }
        if name.is_some_and(|n| n > names) {
            return Err(invalid(
                label,
                format!("level {own}: name index out of range"),
            ));
        }
    }
    let mut decl_of_name = HashMap::new();
    for (slot, d) in head.decls.iter().enumerate() {
        for &n in &d.names {
            if n == 0 || n > names {
                return Err(invalid(
                    label,
                    format!("declaration {slot}: name index {n} out of range"),
                ));
            }
            if head.override_count > 0 {
                decl_of_name.insert(n, slot as u32);
            }
        }
    }
    let mut max_copy = None;
    for (k, c) in head.consts.iter().enumerate() {
        if c.name == 0 || c.name > names {
            return Err(invalid(
                label,
                format!("constant row {k}: name index {} out of range", c.name),
            ));
        }
        if c.decl.is_some_and(|d| d >= decls) {
            return Err(invalid(
                label,
                format!("constant row {k}: declaration slot out of range"),
            ));
        }
        if c.holder
            .record()
            .is_some_and(|h| h.env_idx == head.env_idx && h.slot >= decls)
        {
            return Err(invalid(
                label,
                format!("constant row {k}: its record's slot is out of range"),
            ));
        }
        if c.holder.in_base() && (c.decl.is_some() || c.copy.is_none()) {
            return Err(invalid(
                label,
                format!(
                    "constant row {k}: its record is a base library's, so it has no declaration \
                     slot and it has its own copy"
                ),
            ));
        }
        if let Some(i) = c.copy {
            max_copy = Some(max_copy.map_or(i, |m: u32| m.max(i)));
        }
    }
    Ok(HeadFacts {
        names,
        levels,
        exprs: head.expr_count,
        decls,
        max_copy,
        decl_of_name,
    })
}

/// Record `k` of a section: `offsets[k]..offsets[k + 1]` of `bytes`.
fn record<'b>(
    offsets: &[u32],
    bytes: &'b [u8],
    k: u32,
    label: &str,
    what: &str,
) -> LibraryResult<&'b [u8]> {
    let i = k as usize;
    let (Some(&a), Some(&b)) = (offsets.get(i), offsets.get(i + 1)) else {
        return Err(invalid(label, format!("{what} {k} out of range")));
    };
    bytes
        .get(a as usize..b as usize)
        .ok_or_else(|| invalid(label, format!("{what} {k} out of the body")))
}

/// The first index of a record that is out of range, if any.
#[derive(Clone, Copy)]
struct BadRef {
    pool: &'static str,
    index: u32,
}

/// `RecordStore::push_decl` on a cache record: every name it references
/// exists, every expression root exists.
fn check_decl(d: &mut CDecl, facts: &HeadFacts) -> Option<BadRef> {
    let bad: Cell<Option<BadRef>> = Cell::new(None);
    d.refs_mut(
        &mut |n| {
            if *n > facts.names && bad.get().is_none() {
                bad.set(Some(BadRef {
                    pool: "name",
                    index: *n,
                }));
            }
        },
        &mut |e| {
            if *e >= facts.exprs && bad.get().is_none() {
                bad.set(Some(BadRef {
                    pool: "expression",
                    index: *e,
                }));
            }
        },
    );
    bad.get()
}

/// The name indices of a record's constants, in record order.
fn constant_names(d: &CDecl) -> Vec<u32> {
    match d {
        CDecl::Axiom(c, _)
        | CDecl::Quot(c, _)
        | CDecl::Defn(c, ..)
        | CDecl::Thm(c, ..)
        | CDecl::Opaque(c, ..) => vec![c.name],
        CDecl::Inductive(types, ctors, recs) => types
            .iter()
            .map(|t| t.common.name)
            .chain(ctors.iter().map(|c| c.common.name))
            .chain(recs.iter().map(|r| r.common.name))
            .collect(),
    }
}

/// The body against its head.
fn validate_body(body: &ModuleBody, facts: &HeadFacts, label: &str) -> LibraryResult<Validated> {
    let mut out = Validated {
        names: u64::from(facts.names),
        levels: u64::from(facts.levels),
        ..Validated::default()
    };
    // `RecordStore::push_expr`: names and levels exist, children are before
    // their parent.
    for k in 0..facts.exprs {
        let bytes = record(&body.expr_offsets, &body.expr_bytes, k, label, "expression")?;
        let mut c: CExpr =
            decode(bytes).map_err(|e| invalid(label, format!("expression {k}: {e}")))?;
        let bad: Cell<Option<BadRef>> = Cell::new(None);
        c.refs_mut(
            &mut |n| {
                if *n > facts.names && bad.get().is_none() {
                    bad.set(Some(BadRef {
                        pool: "name",
                        index: *n,
                    }));
                }
            },
            &mut |l| {
                if *l > facts.levels && bad.get().is_none() {
                    bad.set(Some(BadRef {
                        pool: "level",
                        index: *l,
                    }));
                }
            },
            &mut |e| {
                if *e >= k && bad.get().is_none() {
                    bad.set(Some(BadRef {
                        pool: "expression",
                        index: *e,
                    }));
                }
            },
        );
        if let Some(b) = bad.get() {
            return Err(invalid(
                label,
                format!("expression {k}: {} index {} out of range", b.pool, b.index),
            ));
        }
        out.exprs += 1;
    }
    for slot in 0..facts.decls {
        let bytes = record(
            &body.decl_offsets,
            &body.decl_bytes,
            slot,
            label,
            "declaration",
        )?;
        let mut d: CDecl =
            decode(bytes).map_err(|e| invalid(label, format!("declaration {slot}: {e}")))?;
        if let Some(b) = check_decl(&mut d, facts) {
            return Err(invalid(
                label,
                format!(
                    "declaration {slot}: {} index {} out of range",
                    b.pool, b.index
                ),
            ));
        }
        out.decls += 1;
    }
    if facts
        .max_copy
        .is_some_and(|m| m as usize >= body.copies.len())
    {
        return Err(invalid(
            label,
            "a constant row names a copy the body does not have",
        ));
    }
    for (k, copy) in body.copies.iter().enumerate() {
        let mut d = copy.clone();
        if let Some(b) = check_decl(&mut d, facts) {
            return Err(invalid(
                label,
                format!("copy {k}: {} index {} out of range", b.pool, b.index),
            ));
        }
        out.copies += 1;
    }
    for (k, ov) in body.overrides.iter().enumerate() {
        let Some(&slot) = facts.decl_of_name.get(&ov.name) else {
            return Err(invalid(label, "override of no declaration"));
        };
        let mut d = ov.decl.clone();
        if let Some(b) = check_decl(&mut d, facts) {
            return Err(invalid(
                label,
                format!("override {k}: {} index {} out of range", b.pool, b.index),
            ));
        }
        let own = constant_names(&ov.decl);
        let [own] = own.as_slice() else {
            return Err(invalid(label, "an override is not one constant"));
        };
        let bytes = record(
            &body.decl_offsets,
            &body.decl_bytes,
            slot,
            label,
            "declaration",
        )?;
        let of: CDecl =
            decode(bytes).map_err(|e| invalid(label, format!("declaration {slot}: {e}")))?;
        if !constant_names(&of).contains(own) {
            return Err(invalid(label, "override of a constant the record lacks"));
        }
        out.overrides += 1;
    }
    Ok(out)
}

/// Validate a module file: decompress its body and run every check the
/// decoder would run on its names, levels, expression records, declaration
/// records, copies and overrides, without building a kernel term.
///
/// The body stays loaded in `file`; the caller drops the file when the
/// decompressed bytes are not to be kept.
///
/// # Errors
/// The first check that fails, with the file's label and the record.
pub fn validate_module(file: &mut ModuleFile) -> LibraryResult<Validated> {
    let label = file.label.clone();
    let facts = validate_head(&file.head, &label)?;
    let body = file.body()?;
    validate_body(body, &facts, &label)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cache::format::{encode, CBinder, CBinderInfo, CConst};
    use crate::cache::module::{encode_module_file, sha256_hex, FORMAT_VERSION};

    /// A module with a two-name pool, one level and the given expression
    /// records and copies (no declaration record).
    fn module(exprs: &[CExpr], copies: Vec<CDecl>, levels: Vec<CLevel>) -> ModuleFile {
        let mut expr_offsets = vec![0u32];
        let mut expr_bytes = Vec::new();
        for e in exprs {
            expr_bytes.extend_from_slice(&encode(e).expect("encode"));
            expr_offsets.push(expr_bytes.len() as u32);
        }
        let head = ModuleHead {
            module: Vec::new(),
            env_idx: 0,
            is_module: true,
            imports: Vec::new(),
            names: vec![CName::Str(0, "A".into()), CName::Str(1, "b".into())],
            levels,
            expr_count: exprs.len() as u32,
            decls: Vec::new(),
            consts: Vec::new(),
            override_count: 0,
        };
        let empty_tables = encode(&crate::tables::TableSet::default()).expect("tables");
        let body = ModuleBody {
            expr_offsets,
            expr_bytes,
            decl_offsets: vec![0],
            decl_bytes: Vec::new(),
            overrides: Vec::new(),
            tables_private: empty_tables.clone(),
            tables_exported: empty_tables.clone(),
            exported_same: Vec::new(),
            tables_server: empty_tables,
            server_same: Vec::new(),
            copies,
        };
        let bytes = encode_module_file(&head, &body, FORMAT_VERSION).expect("file");
        ModuleFile::open(&bytes, &sha256_hex(&bytes), "t.oxlib").expect("open")
    }

    fn sort0() -> CExpr {
        CExpr::Sort(0)
    }

    #[test]
    fn a_well_formed_module_validates() {
        let exprs = [
            sort0(),
            CExpr::Const(2, vec![1]),
            CExpr::App(1, 0),
            CExpr::ForallE(CBinder {
                name: 1,
                ty: 0,
                body: 2,
                info: CBinderInfo::Default,
            }),
        ];
        let copy = CDecl::Axiom(
            CConst {
                name: 2,
                level_params: vec![1],
                ty: 3,
            },
            false,
        );
        let mut f = module(&exprs, vec![copy], vec![CLevel::Param(1)]);
        let v = validate_module(&mut f).expect("valid");
        assert_eq!((v.exprs, v.copies, v.names, v.levels), (4, 1, 2, 1));
    }

    #[test]
    fn a_child_that_is_not_before_its_parent_is_refused() {
        let mut f = module(&[sort0(), CExpr::App(0, 1)], Vec::new(), Vec::new());
        let e = validate_module(&mut f).expect_err("forward reference");
        assert!(
            e.to_string()
                .contains("expression 1: expression index 1 out of range"),
            "{e}"
        );
    }

    #[test]
    fn a_name_or_level_out_of_its_pool_is_refused() {
        let mut f = module(&[CExpr::Const(3, Vec::new())], Vec::new(), Vec::new());
        let e = validate_module(&mut f).expect_err("name");
        assert!(e.to_string().contains("name index 3 out of range"), "{e}");
        let mut f = module(&[CExpr::Sort(2)], Vec::new(), vec![CLevel::Param(1)]);
        let e = validate_module(&mut f).expect_err("level");
        assert!(e.to_string().contains("level index 2 out of range"), "{e}");
        let mut f = module(&[sort0()], Vec::new(), vec![CLevel::Succ(1)]);
        let e = validate_module(&mut f).expect_err("level record");
        assert!(e.to_string().contains("level 1"), "{e}");
    }

    #[test]
    fn a_copy_with_a_root_out_of_the_pool_is_refused() {
        let copy = CDecl::Axiom(
            CConst {
                name: 1,
                level_params: Vec::new(),
                ty: 9,
            },
            false,
        );
        let mut f = module(&[sort0()], vec![copy], Vec::new());
        let e = validate_module(&mut f).expect_err("copy");
        assert!(
            e.to_string()
                .contains("copy 0: expression index 9 out of range"),
            "{e}"
        );
    }

    /// The validator and the decoder's own store (`ModuleFile::full_store`,
    /// which runs `RecordStore::from_parts`) refuse the same pools.
    #[test]
    fn the_decoders_store_refuses_what_the_validator_refuses() {
        let meta = oxilean_export::Meta {
            exporter_name: String::new(),
            exporter_version: String::new(),
            lean_githash: String::new(),
            lean_version: String::new(),
            format_version: "3.1.0".into(),
        };
        let cases: Vec<(Vec<CExpr>, Vec<CLevel>)> = vec![
            (vec![sort0(), CExpr::App(0, 1)], Vec::new()),
            (vec![CExpr::Const(3, Vec::new())], Vec::new()),
            (vec![CExpr::Sort(2)], vec![CLevel::Param(1)]),
            (vec![CExpr::Const(1, vec![4])], vec![CLevel::Param(2)]),
            (vec![sort0(), CExpr::MData(Vec::new(), 1)], Vec::new()),
            (vec![sort0(), CExpr::Proj(5, 0, 0)], Vec::new()),
        ];
        for (exprs, levels) in cases {
            let mut f = module(&exprs, Vec::new(), levels.clone());
            assert!(validate_module(&mut f).is_err(), "{exprs:?}");
            let mut g = module(&exprs, Vec::new(), levels);
            assert!(g.full_store(&meta).is_err(), "{exprs:?}");
        }
        let ok = [sort0(), CExpr::App(0, 0)];
        let mut f = module(&ok, Vec::new(), Vec::new());
        assert!(validate_module(&mut f).is_ok());
        let mut g = module(&ok, Vec::new(), Vec::new());
        assert!(g.full_store(&meta).is_ok());
    }
}
