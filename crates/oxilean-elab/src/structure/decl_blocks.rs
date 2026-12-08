//! The [`StructureElaborator`] on the parts of a `structure` / `class`
//! declaration that the parser keeps since the full block grammar was
//! added.
//!
//! Used: parameters (as [`StructureInfo::params`]), parents by their head
//! name (with their arguments passed on to
//! [`StructureElaborator::process_parent`]), an explicit constructor name,
//! field binders (folded into the field type), several names in one field
//! group, the binder kind of a field (as its [`BinderInfo`]) and a
//! default-value override of an inherited field (`(f := v)`, which sets the
//! default of the inherited field `f`).
//!
//! Rejected with an explicit [`StructElabError::Other`]: a result sort
//! (`structure S : Prop`; [`StructureInfo`] has no sort), a parent with a
//! projection name or whose head is not a name, `private` / `protected`
//! on the constructor or a field, binder updates on the constructor
//! (`toLp (p) ::`), an override of a field that is not
//! inherited, and `deriving` clauses.

use oxilean_kernel::{BinderInfo, Expr, Level, Name};
use oxilean_parse::{
    Binder, BinderKind, DeclModifier, FieldDecl, Located, StructCtor, StructParent, SurfaceExpr,
};

use super::functions::surface_to_placeholder_type;
use super::types::{FieldInfo, StructElabError, StructureElaborator, StructureInfo};

/// The parts of a `structure` / `class` declaration, borrowed from the
/// `Decl` being elaborated.
pub(super) struct BlockParts<'a> {
    /// Declaration name.
    pub(super) name: &'a str,
    /// Universe parameters.
    pub(super) univ_params: &'a [String],
    /// Parameters.
    pub(super) params: &'a [Binder],
    /// Result sort.
    pub(super) ty: Option<&'a Located<SurfaceExpr>>,
    /// Parents.
    pub(super) extends: &'a [StructParent],
    /// Explicit constructor.
    pub(super) ctor: Option<&'a StructCtor>,
    /// Fields.
    pub(super) fields: &'a [FieldDecl],
    /// `deriving` classes.
    pub(super) deriving: &'a [String],
}

/// An explicit error for `what` in declaration `name`.
fn unsupported(what: &str, name: &str) -> StructElabError {
    StructElabError::Other(format!("{} are not supported yet (in '{}')", what, name))
}

/// The kernel binder info of a surface binder kind.
pub(super) fn binder_info_of(kind: &BinderKind) -> BinderInfo {
    match kind {
        BinderKind::Default => BinderInfo::Default,
        BinderKind::Implicit => BinderInfo::Implicit,
        BinderKind::StrictImplicit => BinderInfo::StrictImplicit,
        BinderKind::Instance => BinderInfo::InstImplicit,
    }
}

/// Reject a `private` / `protected` modifier.
fn check_modifier(
    modifier: Option<&DeclModifier>,
    what: &str,
    name: &str,
) -> Result<(), StructElabError> {
    match modifier {
        Some(m) => Err(unsupported(&format!("{} {}", m.keyword(), what), name)),
        None => Ok(()),
    }
}

/// Head name and arguments of a parent term (`Module R M` gives `Module`
/// and `[R, M]`).
fn split_parent(name: &str, parent: &StructParent) -> Result<(Name, Vec<Expr>), StructElabError> {
    if parent.proj_name.is_some() {
        return Err(unsupported("parent projection names", name));
    }
    let head = parent
        .head_name()
        .ok_or_else(|| unsupported("parents whose head is not a name", name))?;
    let mut args = Vec::new();
    let mut term = &parent.ty.value;
    while let SurfaceExpr::App(fun, arg) = term {
        args.push(surface_to_placeholder_type(&arg.value));
        term = &fun.value;
    }
    args.reverse();
    Ok((Name::str(head), args))
}

/// Elaborate the fields written in the declaration: one [`FieldInfo`]
/// per name of a field group, the field binders folded into its type.
/// Default-value overrides (`(f := v)`) are returned separately.
#[allow(clippy::type_complexity)]
pub(super) fn own_fields(
    struct_name: &Name,
    fields: &[FieldDecl],
) -> Result<(Vec<FieldInfo>, Vec<(Name, Expr)>), StructElabError> {
    let mut result = Vec::new();
    let mut overrides = Vec::new();
    let mut seen_names: Vec<&str> = Vec::new();
    for field in fields {
        check_modifier(field.modifier.as_ref(), "fields", &struct_name.to_string())?;
        let default_val = field
            .default
            .as_ref()
            .map(|d| surface_to_placeholder_type(&d.value));
        let Some(ty) = field.full_type() else {
            // `(f := v)` without a type: a new default for an inherited field.
            for name in &field.names {
                let value = default_val.clone().ok_or_else(|| {
                    StructElabError::Other(format!(
                        "field '{}' of '{}' has neither a type nor a default value",
                        name, struct_name
                    ))
                })?;
                overrides.push((Name::str(name), value));
            }
            continue;
        };
        let field_ty = surface_to_placeholder_type(&ty.value);
        for name in &field.names {
            if seen_names.contains(&name.as_str()) {
                return Err(StructElabError::DuplicateField(format!(
                    "duplicate field '{}' in structure '{}'",
                    name, struct_name
                )));
            }
            seen_names.push(name);
            result.push(FieldInfo {
                name: Name::str(name),
                ty: field_ty.clone(),
                binder_info: binder_info_of(&field.binder_kind),
                default_val: default_val.clone(),
                proj_name: Name::str(format!("{}.{}", struct_name, name)),
                idx: result.len(),
                is_inherited: false,
                from_parent: None,
            });
        }
    }
    Ok((result, overrides))
}

impl StructureElaborator<'_> {
    /// Elaborate a `structure` (`is_class == false`) or a `class`.
    pub(super) fn elaborate_block(
        &mut self,
        parts: BlockParts<'_>,
        is_class: bool,
    ) -> Result<StructureInfo, StructElabError> {
        let name = parts.name;
        if parts.ty.is_some() {
            return Err(unsupported("structure result sorts", name));
        }
        if !parts.deriving.is_empty() {
            return Err(unsupported("deriving clauses", name));
        }
        let struct_name = Name::str(name);
        let parents = parts
            .extends
            .iter()
            .map(|p| split_parent(name, p))
            .collect::<Result<Vec<_>, _>>()?;
        let parent_names: Vec<Name> = parents.iter().map(|(n, _)| n.clone()).collect();
        self.check_circular_inheritance(&struct_name, &parent_names)?;
        let mut all_fields: Vec<FieldInfo> = Vec::new();
        for (parent_name, args) in &parents {
            if is_class {
                if let Some(parent_info) = self.structures.get(parent_name) {
                    if !parent_info.is_class {
                        return Err(StructElabError::InvalidClass(format!(
                            "parent '{}' is not a class",
                            parent_name
                        )));
                    }
                }
            }
            for pf in self.process_parent(parent_name, args)? {
                if !all_fields.iter().any(|f| f.name == pf.name) {
                    all_fields.push(pf);
                }
            }
        }
        let (own, overrides) = own_fields(&struct_name, parts.fields)?;
        for (field_name, value) in overrides {
            let field = all_fields
                .iter_mut()
                .find(|f| f.name == field_name)
                .ok_or_else(|| {
                    StructElabError::Other(format!(
                        "default value for '{}' in '{}', which is not an inherited field",
                        field_name, name
                    ))
                })?;
            field.default_val = Some(value);
        }
        for field in &own {
            if all_fields.iter().any(|f| f.name == field.name) {
                return Err(StructElabError::DuplicateField(format!(
                    "field '{}' already exists (inherited from parent)",
                    field.name
                )));
            }
        }
        all_fields.extend(own);
        for (i, f) in all_fields.iter_mut().enumerate() {
            f.idx = i;
        }
        let ctor_name = match parts.ctor {
            Some(ctor) => {
                check_modifier(ctor.modifier.as_ref(), "constructors", name)?;
                if !ctor.binders.is_empty() {
                    return Err(unsupported("constructor binder updates", name));
                }
                Name::str(format!("{}.{}", name, ctor.name))
            }
            None => Name::str(format!("{}.mk", name)),
        };
        let params = parts
            .params
            .iter()
            .map(|b| {
                let ty =
                    b.ty.as_ref()
                        .map(|t| surface_to_placeholder_type(&t.value))
                        .unwrap_or_else(|| Expr::Sort(Level::succ(Level::zero())));
                (Name::str(&b.name), ty, binder_info_of(&b.info))
            })
            .collect();
        Ok(StructureInfo {
            name: struct_name,
            univ_params: parts.univ_params.iter().map(Name::str).collect(),
            params,
            fields: all_fields,
            parent_structs: parent_names,
            is_class,
            mk_name: ctor_name.clone(),
            ctor_name,
        })
    }
}
