//! **The structures of the toolchain** (wave W11, step S4v, third run, item 3): what Lean's
//! structure extension records about the fields and parents of every structure of
//! `import Lean, Lake`, as shipped data
//! ([`crate::grammar::embedded::CORE_STRUCTURES`], `data/core.structures.jsonl`).
//!
//! The table is computed from Lean's environment by `tools/lean-grammar-dump`
//! (`grammardump structures`, `GD/Structures.lean`): one record per constant `S` with
//! `isStructure env S` (`Lean/Structure.lean:278-279`), holding the answers of Lean's own
//! accessors: `getStructureFields` (`:165-166`: the direct fields in the order of the
//! constructor, the subobject fields `toP` included), `isSubobjectField?` per field,
//! `getStructureParentInfo` (`:186-187`: the parents in the order of the `extends` clause, each
//! with its subobject flag and the last component of its projection function) and
//! `getStructureFieldsFlattened` (`:247-269`, with the subobject fields). `structureExt` exports
//! every entry unfiltered (`:88-94`) and `getStructureInfo?` reads the entries of the module that
//! declares the constant (`:134-137`), so a record holds for every file that sees the constant,
//! whatever else it imports; a file cannot change it (`registerStructure` refuses a registered
//! name, `:115-116`; `setStructureParents` acts on structures of the current module only,
//! `:128-131`).
//!
//! What reads it: rule (g) of [`super::generated`] (`checkIfShadowingStructureField`,
//! `Lean/Elab/DeclModifiers.lean:256-264`: a declaration name `S.f` is refused exactly when `S`
//! is a structure and `f` is one of its flattened fields), and [`super::structure_parents`]
//! (the fields a structure of a file gets from a toolchain parent).
//!
//! ```
//! use oxilean_syntax::env::structures::toolchain_structures;
//! use oxilean_syntax::name::Name;
//! let table = toolchain_structures();
//! // `class Monad m extends Applicative m, Bind m`: `pure` is inherited, no constant `Monad.pure`.
//! let monad = table.get(&Name::dotted("Monad")).expect("Monad is a structure");
//! assert!(monad.flattened.iter().any(|f| f == "pure"));
//! assert!(!monad.fields.iter().any(|f| f == "pure"));
//! // `List` is an inductive type and no structure: no field can be shadowed below it.
//! assert!(table.get(&Name::dotted("List")).is_none());
//! assert!(!table.has_flattened_field(&Name::dotted("List"), "length"));
//! assert!(table.has_flattened_field(&Name::dotted("Monad"), "pure"));
//! ```

use crate::grammar::embedded;
use crate::name::Name;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::sync::OnceLock;

/// A parent of a structure (`StructureParentInfo`, `Lean/Structure.lean:49-56`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StructureParent {
    /// The parent structure.
    #[serde(rename = "struct")]
    pub structure: Name,
    /// Whether the parent is represented as a subobject (then a direct field of the same
    /// name exists).
    #[serde(rename = "sub")]
    pub subobject: bool,
    /// The last component of the projection function: `S ++ proj` is a constant.
    pub proj: String,
}

/// One structure (`StructureInfo`, `Lean/Structure.lean:61-71`): of the toolchain (the shipped
/// table), or of a file or an imported module, computed by [`super::structure_parents`] and
/// carried by module summaries (`decl_structs`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StructureRecord {
    /// `getStructureFields`: the direct fields in the order of the constructor, subobject
    /// fields included.
    pub fields: Vec<String>,
    /// The direct fields that are subobject fields, with the embedded parent structure.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub subobjects: BTreeMap<String, Name>,
    /// `getStructureParentInfo`: the parents in the order of the `extends` clause.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parents: Vec<StructureParent>,
    /// `getStructureFieldsFlattened` with the subobject fields: the list
    /// `checkIfShadowingStructureField` reads.
    pub flattened: Vec<String>,
}

/// A line of `data/core.structures.jsonl` (`GD/Structures.lean`, the format).
#[derive(Deserialize)]
struct Line {
    name: Name,
    fields: Vec<String>,
    #[serde(default)]
    sub: BTreeMap<String, Name>,
    #[serde(default)]
    parents: Vec<StructureParent>,
    /// Left out by the tool when it equals `fields`.
    #[serde(default)]
    flat: Option<Vec<String>>,
}

/// The structures of the toolchain by name.
#[derive(Clone, Debug, Default)]
pub struct ToolchainStructures {
    map: HashMap<Name, StructureRecord>,
}

impl ToolchainStructures {
    /// Parses the text of `data/core.structures.jsonl`.
    ///
    /// ```
    /// use oxilean_syntax::env::structures::ToolchainStructures;
    /// use oxilean_syntax::name::Name;
    /// let text = concat!(
    ///     "{\"fields\":[\"a\"],\"name\":\"A\"}\n",
    ///     "{\"fields\":[\"toA\",\"b\"],\"flat\":[\"toA\",\"a\",\"b\"],\"name\":\"B\",",
    ///     "\"parents\":[{\"proj\":\"toA\",\"struct\":\"A\",\"sub\":true}],\"sub\":{\"toA\":\"A\"}}\n",
    /// );
    /// let table = ToolchainStructures::parse(text).expect("two records");
    /// assert_eq!(table.len(), 2);
    /// assert!(table.has_flattened_field(&Name::dotted("B"), "a"));
    /// assert!(!table.has_flattened_field(&Name::dotted("A"), "b"));
    /// assert!(ToolchainStructures::parse("{\"name\":\"A\"}\n").is_err());
    /// ```
    pub fn parse(text: &str) -> Result<ToolchainStructures, String> {
        let mut map = HashMap::new();
        for (n, line) in text.lines().enumerate() {
            if line.trim().is_empty() {
                continue;
            }
            let rec: Line = serde_json::from_str(line)
                .map_err(|e| format!("core.structures.jsonl line {}: {e}", n + 1))?;
            let flattened = rec.flat.unwrap_or_else(|| rec.fields.clone());
            let previous = map.insert(
                rec.name.clone(),
                StructureRecord {
                    fields: rec.fields,
                    subobjects: rec.sub,
                    parents: rec.parents,
                    flattened,
                },
            );
            if previous.is_some() {
                return Err(format!(
                    "core.structures.jsonl line {}: `{}` twice",
                    n + 1,
                    rec.name
                ));
            }
        }
        Ok(ToolchainStructures { map })
    }

    /// The record of the structure `name` (`getStructureInfo?`); `None`: no structure
    /// (`isStructure` false).
    pub fn get(&self, name: &Name) -> Option<&StructureRecord> {
        self.map.get(name)
    }

    /// Whether `field` is one of `getStructureFieldsFlattened env name` (false when `name` is
    /// no structure): the test of `checkIfShadowingStructureField`
    /// (`Lean/Elab/DeclModifiers.lean:256-264`).
    pub fn has_flattened_field(&self, name: &Name, field: &str) -> bool {
        self.get(name)
            .is_some_and(|r| r.flattened.iter().any(|f| f == field))
    }

    /// The number of structures.
    pub fn len(&self) -> usize {
        self.map.len()
    }

    /// `true` for a table without a record.
    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    /// The structures, in no particular order.
    pub fn iter(&self) -> impl Iterator<Item = (&Name, &StructureRecord)> {
        self.map.iter()
    }
}

/// The shipped table ([`embedded::CORE_STRUCTURES`]), parsed once. A text that does not parse
/// (it is checked by the default test `tests/structures_table.rs`) gives the empty table only
/// in a build whose data file was damaged; [`shipped_table_error`] says so.
pub fn toolchain_structures() -> &'static ToolchainStructures {
    &shipped().0
}

/// The parse error of the shipped table, if any (`None` for the released data).
pub fn shipped_table_error() -> Option<&'static str> {
    shipped().1.as_deref()
}

fn shipped() -> &'static (ToolchainStructures, Option<String>) {
    static TABLE: OnceLock<(ToolchainStructures, Option<String>)> = OnceLock::new();
    TABLE.get_or_init(
        || match ToolchainStructures::parse(embedded::CORE_STRUCTURES) {
            Ok(t) => (t, None),
            Err(e) => (ToolchainStructures::default(), Some(e)),
        },
    )
}
