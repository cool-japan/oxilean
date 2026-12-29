//! **What the evaluator knows about the constants a definition names** (task 4.5, C-t).
//!
//! Elaborating `f a (x := b)` needs the parameters of `f` (which are parsers, which are proofs,
//! the defaults Lean fills in for the omitted ones) and what the grammar dump writes for `f`
//! (its class: `prim`, `comb`, `opaque`; its arity). Elaborating an identifier in a data
//! position (`leading_parser:leadPrec`) needs the value of the constant. Three sources, layered
//! by the caller ([`ConstInfo`], [`super::super::env::CommandEnv::const_info`]):
//!
//! * the **toolchain**: `data/core.signatures.jsonl` ([`crate::grammar::embedded::CORE_SIGNATURES`],
//!   dumped from Lean by `grammardump signatures`), read once ([`core_const_info`]);
//! * the **constants of the file** that earlier commands declared ([`FileConsts`], from the
//!   effects of the handlers);
//! * the **layers of other modules** (Mathlib): a `def` record gives the parameters and the class,
//!   not the defaults ([`sig_of_def_record`]).

use super::super::outcome::{
    Binder, CommandEffect, ConstValue, ParamDefault, ParserClass, ParserSig, SigParam,
};
use crate::grammar::{DefRecord, ExprTree};
use crate::name::Name;
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

/// What the evaluator of parser-typed definitions knows about a constant.
#[derive(Clone, Debug, PartialEq)]
pub enum ConstInfo {
    /// A constant whose type is `Parser` or `TrailingParser` after its binders.
    Parser(Arc<ParserSig>),
    /// A scalar definition (`Nat`, `String`, `Name`, `Bool`): the leaf an argument naming it
    /// becomes.
    Scalar(ExprTree),
    /// A character mapping (a value of a structure with the two fields `toNormal` and
    /// `toSpecial`, `GD.Walk.isMappingType`).
    Mapping,
    /// A constant of the file being elaborated whose definition no handler produced (made by a
    /// command of another task): what refers to it is not evaluated.
    Foreign,
    /// A character mapping type (a structure with exactly the fields `toNormal` and
    /// `toSpecial`, `GD.Walk.isMappingType`): an argument of this type is a `mapping` leaf.
    MappingType,
    /// A `Nat` constant whose value does not fit in 64 bits (`UInt64.size`): a `nat` leaf
    /// ([`ExprTree::Nat`]) cannot hold it, so what uses its value is not implemented.
    NatBeyondU64,
}

#[derive(Deserialize)]
struct ParamLine {
    name: String,
    binder: String,
    parser: bool,
    proof: bool,
    #[serde(rename = "type")]
    ty: String,
    #[serde(default)]
    default: Option<ExprTree>,
    #[serde(default)]
    default_text: Option<String>,
    #[serde(default)]
    auto: Option<String>,
}

#[derive(Deserialize)]
struct SigLine {
    #[serde(rename = "type")]
    record: String,
    name: Name,
    #[serde(default)]
    class: Option<String>,
    #[serde(default)]
    result: Option<Name>,
    #[serde(default)]
    params: Vec<ParamLine>,
    #[serde(default)]
    value: Option<ExprTree>,
}

fn binder_of(text: &str) -> Binder {
    match text {
        "implicit" => Binder::Implicit,
        "strictImplicit" => Binder::StrictImplicit,
        "instImplicit" => Binder::InstImplicit,
        _ => Binder::Default,
    }
}

fn class_of(text: &str) -> Option<ParserClass> {
    match text {
        "prim" => Some(ParserClass::Prim),
        "comb" => Some(ParserClass::Comb),
        "opaque" => Some(ParserClass::Opaque),
        _ => None,
    }
}

/// Reads the lines of a signatures file (`grammardump signatures`): every `signature` and
/// `value` line, by constant. A line that does not read is an error (the shipped file is
/// checked by the tests).
pub fn read_signatures(text: &str) -> Result<HashMap<Name, ConstInfo>, String> {
    let mut out = HashMap::new();
    for (n, line) in text.lines().enumerate().filter(|(_, l)| !l.is_empty()) {
        let rec: SigLine = match serde_json::from_str(line) {
            Ok(r) => r,
            Err(e) => match big_nat_value(line) {
                Some(name) => {
                    out.insert(name, ConstInfo::NatBeyondU64);
                    continue;
                }
                None => return Err(format!("line {}: {e}", n + 1)),
            },
        };
        match rec.record.as_str() {
            "signature" => {
                let class = rec
                    .class
                    .as_deref()
                    .and_then(class_of)
                    .ok_or_else(|| format!("line {}: no class", n + 1))?;
                let trailing = rec
                    .result
                    .as_ref()
                    .is_some_and(|r| r.to_string() == "Lean.Parser.TrailingParser");
                let params: Vec<SigParam> = rec
                    .params
                    .into_iter()
                    .map(|p| SigParam {
                        name: p.name,
                        binder: binder_of(&p.binder),
                        parser: p.parser,
                        proof: p.proof,
                        ty: p.ty,
                        default: match (p.default, p.default_text, p.auto) {
                            (Some(t), _, _) => Some(ParamDefault::Value(t)),
                            (None, Some(text), _) => Some(ParamDefault::Unwalkable(text)),
                            (None, None, Some(tac)) => Some(ParamDefault::Tactic(tac)),
                            (None, None, None) => None,
                        },
                    })
                    .collect();
                out.insert(
                    rec.name.clone(),
                    ConstInfo::Parser(Arc::new(ParserSig {
                        name: rec.name,
                        class,
                        trailing,
                        params: params.into(),
                    })),
                );
            }
            "value" => {
                let value = rec
                    .value
                    .ok_or_else(|| format!("line {}: a value line without value", n + 1))?;
                out.insert(rec.name, ConstInfo::Scalar(value));
            }
            other => return Err(format!("line {}: unknown record type {other}", n + 1)),
        }
    }
    Ok(out)
}

/// A `value` line whose value is a `nat` beyond `u64` (Lean's `Nat` has no bound): its
/// constant.
fn big_nat_value(line: &str) -> Option<Name> {
    #[derive(Deserialize)]
    struct Leaf {
        t: String,
        v: serde_json::Number,
    }
    #[derive(Deserialize)]
    struct BigLine {
        #[serde(rename = "type")]
        record: String,
        name: Name,
        value: Leaf,
    }
    let rec: BigLine = serde_json::from_str(line).ok()?;
    (rec.record == "value" && rec.value.t == "nat" && rec.value.v.as_u64().is_none())
        .then_some(rec.name)
}

/// The toolchain's constants (`data/core.signatures.jsonl`), read once. A shipped file that
/// does not read gives an empty table (the tests check that it reads).
pub fn core_signatures() -> &'static HashMap<Name, ConstInfo> {
    static TABLE: OnceLock<HashMap<Name, ConstInfo>> = OnceLock::new();
    TABLE.get_or_init(|| {
        read_signatures(crate::grammar::embedded::CORE_SIGNATURES).unwrap_or_default()
    })
}

/// The toolchain's information about `name`.
pub fn core_const_info(name: &Name) -> Option<ConstInfo> {
    core_signatures().get(name).cloned()
}

/// The signature a `def` record of another module gives: its parameters without defaults
/// (the dump does not write them) and its class (`expr`: `comb`, `opaque`: `opaque`). `None`
/// for a description (`descr`), which is no `Parser`, and for a record without parameters
/// information. `trailing` is the type the source knows (`ConstSource::leading`).
pub fn sig_of_def_record(rec: &DefRecord, trailing: bool) -> Option<ParserSig> {
    let class = match rec.form.as_str() {
        "expr" => ParserClass::Comb,
        "opaque" => ParserClass::Opaque,
        _ => return None,
    };
    let params: Vec<SigParam> = match (&rec.params, class) {
        (Some(ps), _) => ps
            .iter()
            .map(|p| SigParam {
                name: p.name.clone(),
                binder: Binder::Default,
                parser: p.parser,
                proof: false,
                ty: p.ty.clone(),
                default: None,
            })
            .collect(),
        // An `opaque` record has no parameters field; its type says whether it has any.
        (None, ParserClass::Opaque) => {
            let ty = rec.type_pp.as_deref()?;
            if ty == "Lean.Parser.Parser" || ty == "Lean.Parser.TrailingParser" {
                Vec::new()
            } else {
                return None;
            }
        }
        (None, _) => return None,
    };
    Some(ParserSig {
        name: rec.name.clone(),
        class,
        trailing,
        params: params.into(),
    })
}

/// **The constants of the file declared so far** that the evaluator reads: the parser-typed
/// definitions and scalar constants the handlers produced (task 4.5), by name.
#[derive(Clone, Debug, Default)]
pub struct FileConsts {
    map: HashMap<Name, ConstInfo>,
}

impl FileConsts {
    /// No constant.
    pub fn new() -> FileConsts {
        FileConsts::default()
    }

    /// Adds the constants of a command's effect.
    pub fn apply(&mut self, effect: &CommandEffect) {
        for c in &effect.constants {
            match &c.value {
                // The kernel refuses a safe definition that uses it ("it uses unsafe
                // declaration"): what refers to it is not evaluated.
                ConstValue::Parser(def) if def.is_unsafe => {
                    self.map.insert(c.name.clone(), ConstInfo::Foreign);
                }
                ConstValue::Parser(def) => {
                    self.map
                        .insert(c.name.clone(), ConstInfo::Parser(Arc::new(def.sig.clone())));
                }
                ConstValue::Scalar(leaf) => {
                    self.map
                        .insert(c.name.clone(), ConstInfo::Scalar(leaf.clone()));
                }
                ConstValue::MappingType => {
                    self.map.insert(c.name.clone(), ConstInfo::MappingType);
                }
                ConstValue::Descr { .. } | ConstValue::Category | ConstValue::Mapping(_) => {}
            }
        }
    }

    /// The information about `name`, if a handler produced it.
    pub fn get(&self, name: &Name) -> Option<ConstInfo> {
        self.map.get(name).cloned()
    }

    /// The number of constants.
    pub fn len(&self) -> usize {
        self.map.len()
    }

    /// No constant.
    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_signatures_read() {
        let table = read_signatures(crate::grammar::embedded::CORE_SIGNATURES)
            .expect("data/core.signatures.jsonl reads");
        let sigs = table
            .values()
            .filter(|c| matches!(c, ConstInfo::Parser(_)))
            .count();
        let values = table
            .values()
            .filter(|c| matches!(c, ConstInfo::Scalar(_)))
            .count();
        let big = table
            .values()
            .filter(|c| matches!(c, ConstInfo::NatBeyondU64))
            .count();
        // `UInt64.size` and `Int64.size` (2^64).
        assert_eq!((sigs, values, big), (789, 1557, 2));
        let Some(ConstInfo::Parser(term)) = table.get(&Name::dotted("Lean.Parser.termParser"))
        else {
            panic!("termParser has a signature");
        };
        assert_eq!(term.class, ParserClass::Comb);
        assert!(matches!(
            term.params[0].default,
            Some(ParamDefault::Value(ExprTree::Nat { v: 0, sym: None }))
        ));
        assert!(matches!(
            table.get(&Name::dotted("Lean.Parser.leadPrec")),
            Some(ConstInfo::Scalar(ExprTree::Nat {
                v: 1022,
                sym: Some(_)
            }))
        ));
    }
}
