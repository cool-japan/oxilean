//! **The fields a structure gets from its parents** (wave W11, step S4v, third run, item 2): a
//! port of the parent handling of Lean's structure elaborator, over names alone.
//!
//! `checkIfShadowingStructureField` (`Lean/Elab/DeclModifiers.lean:256-264`) refuses a
//! declaration name `S.f` for every `f` of `getStructureFieldsFlattened env S`
//! (`Lean/Structure.lean:247-269`), and `S.toP` is a constant for every direct parent `P`
//! (the subobject field's projection, or the function `mkCoercionToCopiedParent` makes for a
//! parent that is no subobject, `Lean/Elab/Structure.lean:1410-1441,1444-1490`). Which parent
//! becomes a subobject and which has its fields copied is decided by the elaborator from the
//! field names alone: [`elaborate_structure`] ports that decision function by function
//! (`Lean/Elab/Structure.lean` of the pinned toolchain):
//!
//! | Lean | here |
//! |---|---|
//! | `withParents` (`:868-912`): the parents in the order of the `extends` clause; a duplicate parent structure is skipped with a warning (`:892-894`), and so is a parent that is the structure itself (`:877-880`, taken out by the caller, `env::context`'s `structure_record`, eighth run of step S4v); the projection name is the written one (`extends h : P`) or `mkToParentName` (`:858-859`: `"to" ++` the last component of the parent structure's name) | [`elaborate_structure`] |
//! | `withStruct` (`:752-841`): a field of that name that is a parent is reused (`:763-769`); inside a subobject the parent is an `otherParent` (`:811-813`); else it is copied when it has no fields while a constructor field exists already, or when one of its flattened fields (without subobject fields, `:785`) is there already (`:821-826`), and a subobject otherwise (`:827-833`) | `Elab::with_struct` |
//! | `withStructFields` (`:699-744`): the direct fields in constructor order (`getStructureFields`), then the parents that are no subobjects (`goParents`, `:719-730`) | `Elab::with_struct_fields` |
//! | `withStructField` (`:640-690`): a subobject field recurses; a field that exists is reused; a new one is `fromSubobject` inside a subobject and `copiedField` otherwise | `Elab::with_struct_field` |
//! | `withFields` (`:1009-1080`): the structure's own fields; a name that exists as a copied or inherited field is a default-value override, no new field | [`elaborate_structure`] |
//! | the resulting `StructureInfo`: the fields represented in the constructor (`StructFieldKind.isInCtor`, `:148-149`: new, copied, subobject) and `getStructureFieldsFlattenedAux` over them | [`elaborate_structure`]'s record |
//!
//! Where Lean's elaborator throws (a name conflict with a parent projection, a field declared
//! twice, two fields for one parent structure) the declaration does not exist in Lean, and
//! where a structure on the way has no record the port cannot follow: both give `None`, and
//! the caller keeps every name below the structure in doubt. What the port cannot check and
//! Lean does: that the type of a reused field or parent is the same (`isDefEq`, `:659`,
//! `:766`; a mismatch is an error of the declaration).
//!
//! Real Lean's answers on a diamond, a named parent, an ancestor's projection, a copied
//! parent and a toolchain class as parent: fixtures `pl_gen_parents`, `pl_gen_parentscopy`,
//! `pl_gen_parentsanc`, `pl_gen_parentstc`, `pl_gen_parentsimp`
//! (`tests/frontend_generated_names_lean.rs`).

use super::structures::{StructureParent, StructureRecord};
use crate::name::Name;
use std::collections::BTreeMap;

/// A parent of an `extends` clause: the written projection name (`extends h : P`) and the
/// structure the parent type names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WrittenParent {
    /// `h` of `extends h : P`.
    pub name: Option<String>,
    /// The parent structure (a resolved constant).
    pub structure: Name,
}

/// `StructFieldKind` (`Lean/Elab/Structure.lean:114-135`).
#[derive(Clone, Debug, PartialEq, Eq)]
enum FieldKind {
    NewField,
    CopiedField,
    FromSubobject,
    Subobject(Name),
    OtherParent(Name),
}

impl FieldKind {
    /// `StructFieldKind.isParent` (`:144-145`).
    fn is_parent(&self) -> bool {
        matches!(self, FieldKind::Subobject(_) | FieldKind::OtherParent(_))
    }

    /// `StructFieldKind.isInCtor` (`:148-149`).
    fn is_in_ctor(&self) -> bool {
        matches!(
            self,
            FieldKind::NewField | FieldKind::CopiedField | FieldKind::Subobject(_)
        )
    }
}

/// Lean throws, or a structure on the way has no record.
struct Unknown;

/// The deepest chain of ancestors followed (a guard against a record that names itself).
const MAX_DEPTH: usize = 64;

/// The state of `StructElabM` the decisions read: the fields so far, by name and kind.
struct Elab<'a> {
    lookup: &'a dyn Fn(&Name) -> Option<StructureRecord>,
    fields: Vec<(String, FieldKind)>,
}

impl Elab<'_> {
    /// `findFieldInfo?` (`:506-508`).
    fn find_field(&self, name: &str) -> Option<&FieldKind> {
        self.fields.iter().find(|(f, _)| f == name).map(|(_, k)| k)
    }

    /// `findParentFieldInfo?` (`:539-541`): a parent field for the structure.
    fn has_parent_field(&self, structure: &Name) -> bool {
        self.fields.iter().any(|(_, k)| match k {
            FieldKind::Subobject(s) | FieldKind::OtherParent(s) => s == structure,
            _ => false,
        })
    }

    /// `getStructureFieldsFlattenedAux` (`Lean/Structure.lean:247-253`).
    fn flattened(
        &self,
        structure: &Name,
        include_subobject_fields: bool,
        out: &mut Vec<String>,
        depth: usize,
    ) -> Result<(), Unknown> {
        if depth > MAX_DEPTH {
            return Err(Unknown);
        }
        let rec = (self.lookup)(structure).ok_or(Unknown)?;
        for f in &rec.fields {
            match rec.subobjects.get(f) {
                Some(parent) => {
                    if include_subobject_fields {
                        out.push(f.clone());
                    }
                    self.flattened(parent, include_subobject_fields, out, depth + 1)?;
                }
                None => out.push(f.clone()),
            }
        }
        Ok(())
    }

    /// `withStruct` (`:752-841`); the answer: whether the parent field is a subobject.
    fn with_struct(
        &mut self,
        field_name: &str,
        structure: &Name,
        in_subobject: bool,
        depth: usize,
    ) -> Result<bool, Unknown> {
        if depth > MAX_DEPTH {
            return Err(Unknown);
        }
        if let Some(kind) = self.find_field(field_name) {
            // `:763-772`: a parent of that name is reused when it is the same structure (Lean
            // tests the types with `isDefEq`); any other field of that name is an error.
            return match kind {
                FieldKind::Subobject(s) if s == structure => Ok(true),
                FieldKind::OtherParent(s) if s == structure => Ok(false),
                _ => Err(Unknown),
            };
        }
        if self.has_parent_field(structure) {
            // `:773-777`: a field for this structure under another name: an error.
            return Err(Unknown);
        }
        // `:778-838`, the main case.
        let mut all_fields = Vec::new();
        self.flattened(structure, false, &mut all_fields, depth)?;
        let subobject = if in_subobject {
            // `:811-813`: inside a subobject a parent cannot be a subobject.
            false
        } else {
            // `:821-826`: no fields while the constructor has one already, or an overlapping
            // field: the fields are copied or reused.
            let elide = all_fields.is_empty() && self.fields.iter().any(|(_, k)| k.is_in_ctor());
            !(elide || all_fields.iter().any(|f| self.find_field(f).is_some()))
        };
        self.with_struct_fields(structure, in_subobject || subobject, depth + 1)?;
        if self.find_field(field_name).is_some() {
            // `:787-789`: the parent's own fields took the name.
            return Err(Unknown);
        }
        let kind = if subobject {
            FieldKind::Subobject(structure.clone())
        } else {
            FieldKind::OtherParent(structure.clone())
        };
        self.fields.push((field_name.to_string(), kind));
        Ok(subobject)
    }

    /// `withStructFields` (`:699-744`).
    fn with_struct_fields(
        &mut self,
        structure: &Name,
        in_subobject: bool,
        depth: usize,
    ) -> Result<(), Unknown> {
        if depth > MAX_DEPTH {
            return Err(Unknown);
        }
        let rec = (self.lookup)(structure).ok_or(Unknown)?;
        // `goFields`: `withStructField` (`:640-690`) for each direct field.
        for f in &rec.fields {
            if let Some(parent) = rec.subobjects.get(f) {
                self.with_struct(f, parent, in_subobject, depth + 1)?;
            } else if let Some(kind) = self.find_field(f) {
                // `:652-661`: a field that exists is reused (Lean tests the types); a parent
                // projection of that name is not a field of a structure Lean accepted.
                if kind.is_parent() {
                    return Err(Unknown);
                }
            } else {
                let kind = if in_subobject {
                    FieldKind::FromSubobject
                } else {
                    FieldKind::CopiedField
                };
                self.fields.push((f.clone(), kind));
            }
        }
        // `goParents` (`:719-730`): the parents that are no subobjects.
        for p in &rec.parents {
            if !p.subobject {
                self.with_struct(&p.proj, &p.structure, in_subobject, depth + 1)?;
            }
        }
        Ok(())
    }
}

/// `mkToParentName` (`Lean/Elab/Structure.lean:858-859`): `"to" ++` the last component of the
/// parent structure's name; `None` when that is no string component.
///
/// ```
/// use oxilean_syntax::env::structure_parents::to_parent_name;
/// use oxilean_syntax::name::Name;
/// assert_eq!(to_parent_name(&Name::dotted("Lake.Workspace")).as_deref(), Some("toWorkspace"));
/// assert_eq!(to_parent_name(&Name::anonymous()), None);
/// ```
pub fn to_parent_name(parent: &Name) -> Option<String> {
    parent
        .erase_macro_scopes()
        .last_str()
        .map(|s| format!("to{s}"))
}

/// What Lean's structure extension holds for a structure with the written `parents` (in the
/// order of the `extends` clause) and the written `own_fields` (in order), given the records
/// of the structures on the way (`lookup`: the file's, the imported modules', the
/// toolchain's); `None` where Lean's elaborator throws or a record is missing.
///
/// ```
/// use oxilean_syntax::env::structure_parents::{elaborate_structure, WrittenParent};
/// use oxilean_syntax::env::structures::StructureRecord;
/// use oxilean_syntax::name::Name;
/// use std::collections::BTreeMap;
/// let n = Name::dotted;
/// let s = |xs: &[&str]| xs.iter().map(|x| x.to_string()).collect::<Vec<_>>();
/// let parent = |p: &str| WrittenParent { name: None, structure: n(p) };
/// let mut known: BTreeMap<Name, StructureRecord> = BTreeMap::new();
/// let lookup = |known: &BTreeMap<Name, StructureRecord>, c: &Name| known.get(c).cloned();
/// // structure A where a : Nat
/// let a = elaborate_structure(&|c| lookup(&known, c), &[], &s(&["a"])).expect("A");
/// known.insert(n("A"), a);
/// // structure B extends A where b : Nat   and   structure C extends A where c : Nat
/// for (name, field) in [("B", "b"), ("C", "c")] {
///     let r = elaborate_structure(&|c| lookup(&known, c), &[parent("A")], &s(&[field]));
///     known.insert(n(name), r.expect("one parent"));
/// }
/// // structure D extends B, C where d : Nat: `C` shares the field `a`, so it is copied.
/// let d = elaborate_structure(&|c| lookup(&known, c), &[parent("B"), parent("C")], &s(&["d"]))
///     .expect("the diamond");
/// assert_eq!(d.fields, s(&["toB", "c", "d"]));
/// assert_eq!(d.flattened, s(&["toB", "toA", "a", "b", "c", "d"]));
/// assert!(d.parents[0].subobject && !d.parents[1].subobject);
/// assert_eq!(d.parents[1].proj, "toC");
/// // A parent without a record: nothing is known.
/// assert!(elaborate_structure(&|c| lookup(&known, c), &[parent("Z")], &[]).is_none());
/// ```
pub fn elaborate_structure(
    lookup: &dyn Fn(&Name) -> Option<StructureRecord>,
    parents: &[WrittenParent],
    own_fields: &[String],
) -> Option<StructureRecord> {
    let mut elab = Elab {
        lookup,
        fields: Vec::new(),
    };
    let mut parent_infos: Vec<StructureParent> = Vec::new();
    // `withParents` (`:868-912`).
    for p in parents {
        let to_parent = match &p.name {
            Some(h) => h.clone(),
            None => to_parent_name(&p.structure)?,
        };
        if parent_infos.iter().any(|q| q.structure == p.structure) {
            // `:892-894`: a duplicate parent structure is skipped with a warning.
            continue;
        }
        if parent_infos.iter().any(|q| q.proj == to_parent) {
            // `:895-897`: the projection name is taken: an error.
            return None;
        }
        let subobject = elab.with_struct(&to_parent, &p.structure, false, 0).ok()?;
        parent_infos.push(StructureParent {
            structure: p.structure.clone(),
            subobject,
            proj: to_parent,
        });
    }
    // `withFields` (`:1009-1080`): the structure's own fields.
    for f in own_fields {
        if parent_infos.iter().any(|q| q.proj == *f) {
            // `:1020-1021`: declared as a projection for a parent: an error.
            return None;
        }
        match elab.find_field(f) {
            None => elab.fields.push((f.clone(), FieldKind::NewField)),
            // A default-value override of an inherited or copied field (`:1052-1080`): no new
            // field (with a type it is Lean's error).
            Some(FieldKind::CopiedField | FieldKind::FromSubobject) => {}
            // Declared twice, or the name of a transitive parent's projection: an error.
            Some(_) => return None,
        }
    }
    // The `StructureInfo`: the fields represented in the constructor, in order.
    let mut record = StructureRecord {
        parents: parent_infos,
        ..StructureRecord::default()
    };
    let mut subobjects = BTreeMap::new();
    for (f, kind) in &elab.fields {
        if !kind.is_in_ctor() {
            continue;
        }
        record.fields.push(f.clone());
        record.flattened.push(f.clone());
        if let FieldKind::Subobject(parent) = kind {
            subobjects.insert(f.clone(), parent.clone());
            elab.flattened(parent, true, &mut record.flattened, 0)
                .ok()?;
        }
    }
    record.subobjects = subobjects;
    Some(record)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::env::structures::toolchain_structures;

    fn n(s: &str) -> Name {
        Name::dotted(s)
    }

    fn strs(xs: &[&str]) -> Vec<String> {
        xs.iter().map(|x| x.to_string()).collect()
    }

    fn parent(p: &str) -> WrittenParent {
        WrittenParent {
            name: None,
            structure: n(p),
        }
    }

    /// The cases real Lean answered (`handover/w11-s4v-work/i7/probe/parents.out`).
    #[test]
    fn the_probe_cases() {
        let mut known: BTreeMap<Name, StructureRecord> = BTreeMap::new();
        let run = |known: &BTreeMap<Name, StructureRecord>,
                   parents: &[WrittenParent],
                   fields: &[&str]| {
            let lookup = |c: &Name| {
                known
                    .get(c)
                    .cloned()
                    .or_else(|| toolchain_structures().get(c).cloned())
            };
            elaborate_structure(&lookup, parents, &strs(fields))
        };
        let a = run(&known, &[], &["a"]).expect("A");
        assert_eq!(a.flattened, strs(&["a"]));
        known.insert(n("A"), a);
        let b = run(&known, &[parent("A")], &["b"]).expect("B");
        assert_eq!(b.fields, strs(&["toA", "b"]));
        known.insert(n("B"), b);
        let c = run(&known, &[parent("A")], &["c"]).expect("C");
        known.insert(n("C"), c);
        // Real Lean: getStructureFieldsFlattened D = [toB, toA, a, b, c, d]; D.toC a constant.
        let d = run(&known, &[parent("B"), parent("C")], &["d"]).expect("D");
        assert_eq!(d.flattened, strs(&["toB", "toA", "a", "b", "c", "d"]));
        assert_eq!(d.fields, strs(&["toB", "c", "d"]));
        assert_eq!(
            d.parents,
            vec![
                StructureParent {
                    structure: n("B"),
                    subobject: true,
                    proj: "toB".into()
                },
                StructureParent {
                    structure: n("C"),
                    subobject: false,
                    proj: "toC".into()
                },
            ]
        );
        known.insert(n("D"), d);
        // A structure that extends the diamond: the copied parent's projection is no field.
        let d2 = run(&known, &[parent("D")], &["x"]).expect("D2");
        assert_eq!(
            d2.flattened,
            strs(&["toD", "toB", "toA", "a", "b", "c", "d", "x"])
        );
        // Real Lean: `structure E extends h : A where a := 5; e : Nat`: flattened [h, a, e].
        let named = WrittenParent {
            name: Some("h".into()),
            structure: n("A"),
        };
        let e = run(&known, &[named], &["a", "e"]).expect("E");
        assert_eq!(e.flattened, strs(&["h", "a", "e"]));
        assert_eq!(e.fields, strs(&["h", "e"]));
        // Real Lean: `structure G (α) extends ToString α, B where g : α`: flattened
        // [toToString, toString, toB, toA, a, b, g] (the toolchain's table for `ToString`).
        let g = run(&known, &[parent("ToString"), parent("B")], &["g"]).expect("G");
        assert_eq!(
            g.flattened,
            strs(&["toToString", "toString", "toB", "toA", "a", "b", "g"])
        );
        // A parent twice: skipped. A parent without a record, a field declared twice, a field
        // named as a parent projection: nothing known.
        let twice = run(&known, &[parent("A"), parent("A")], &["z"]).expect("skipped");
        assert_eq!(twice.flattened, strs(&["toA", "a", "z"]));
        assert!(run(&known, &[parent("Unknown")], &["z"]).is_none());
        assert!(run(&known, &[parent("A")], &["z", "z"]).is_none());
        assert!(run(&known, &[parent("A")], &["toA"]).is_none());
    }

    /// The port gives the toolchain's own records back: every structure of the shipped table
    /// with parents, elaborated from its parents (in the order of the table) and its new
    /// fields, has the direct fields, subobjects, parent flags and flattened fields Lean
    /// recorded for it. New fields: the direct fields that are no subobject field and no
    /// field of an ancestor.
    #[test]
    fn the_toolchain_structures_elaborate_to_their_records() {
        let table = toolchain_structures();
        let lookup = |c: &Name| table.get(c).cloned();
        let mut checked = 0usize;
        let mut differ: Vec<String> = Vec::new();
        for (name, rec) in table.iter() {
            if rec.parents.is_empty() {
                continue;
            }
            // The fields the parents bring (flattened, with their copied parents' fields).
            let mut inherited: Vec<String> = Vec::new();
            let mut stack: Vec<Name> = rec.parents.iter().map(|p| p.structure.clone()).collect();
            while let Some(p) = stack.pop() {
                let Some(r) = table.get(&p) else { continue };
                inherited.extend(r.flattened.iter().cloned());
                stack.extend(r.parents.iter().map(|q| q.structure.clone()));
            }
            let own: Vec<String> = rec
                .fields
                .iter()
                .filter(|f| !rec.subobjects.contains_key(*f) && !inherited.contains(f))
                .cloned()
                .collect();
            let parents: Vec<WrittenParent> = rec
                .parents
                .iter()
                .map(|p| WrittenParent {
                    // The written name when it is not the default one.
                    name: (to_parent_name(&p.structure).as_deref() != Some(p.proj.as_str()))
                        .then(|| p.proj.clone()),
                    structure: p.structure.clone(),
                })
                .collect();
            checked += 1;
            match elaborate_structure(&lookup, &parents, &own) {
                Some(r) if r == *rec => {}
                other => differ.push(format!("{name}: {other:?} vs {rec:?}")),
            }
        }
        assert_eq!(checked, 198);
        assert!(differ.is_empty(), "{} differ: {:#?}", differ.len(), differ);
    }
}
