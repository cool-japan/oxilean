//! Printing of the declarations that keep a body: `structure`, `class`,
//! `class inductive`, `class abbrev`, `inductive` and `alias`.
//!
//! The output is the syntax the parser reads (see
//! `parser_impl::types::decl_blocks`): universe parameters as `Name.{u}`,
//! one field or constructor per line, explicit one-name fields without
//! brackets and the other fields in their brackets, an anonymous instance binder as
//! `[C a]`, and the `deriving` clause on a line of its own.

use super::*;

/// The parts of a `structure` / `class` declaration, borrowed from the
/// `Decl` being printed.
pub(super) struct StructureParts<'a> {
    /// `"structure"` or `"class"`.
    pub(super) keyword: &'a str,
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

impl PrettyPrinter {
    /// Print `Name.{u, v}` and the parameters of a block declaration.
    fn print_block_head(
        &mut self,
        name: &str,
        univ_params: &[String],
        params: &[Binder],
    ) -> fmt::Result {
        write!(self.buffer, " {}", name)?;
        // An untyped implicit first parameter `{x}` right after the name
        // would read back as a universe list, so an empty `.{}` goes first.
        let first_reads_as_universes = matches!(
            params.first(),
            Some(Binder {
                info: BinderKind::Implicit,
                ty: None,
                ..
            })
        );
        if !univ_params.is_empty() || first_reads_as_universes {
            write!(self.buffer, ".{{{}}}", univ_params.join(", "))?;
        }
        for param in params {
            self.print_block_binder(param)?;
        }
        Ok(())
    }
    /// Print one binder of a block header, a field or a constructor:
    /// like [`PrettyPrinter::print_binder_always`], except that an anonymous
    /// instance binder prints as `[C a]`.
    fn print_block_binder(&mut self, binder: &Binder) -> fmt::Result {
        match (&binder.info, &binder.ty) {
            (BinderKind::Instance, Some(ty)) if binder.name == "_" => {
                write!(self.buffer, " [")?;
                self.print_expr(&ty.value)?;
                write!(self.buffer, "]")
            }
            _ => self.print_binder_always(binder),
        }
    }
    /// Print ` : ty` when there is a type.
    fn print_opt_type(&mut self, ty: Option<&Located<SurfaceExpr>>) -> fmt::Result {
        if let Some(ty) = ty {
            write!(self.buffer, " : ")?;
            self.print_expr(&ty.value)?;
        }
        Ok(())
    }
    /// Print a `deriving` clause on its own line.
    fn print_deriving(&mut self, deriving: &[String]) -> fmt::Result {
        if !deriving.is_empty() {
            write!(self.buffer, "\nderiving {}", deriving.join(", "))?;
        }
        Ok(())
    }
    /// Print a `structure` or `class` declaration.
    pub(super) fn print_structure_parts(&mut self, parts: StructureParts<'_>) -> fmt::Result {
        write!(self.buffer, "{}", parts.keyword)?;
        self.print_block_head(parts.name, parts.univ_params, parts.params)?;
        self.print_opt_type(parts.ty)?;
        for (i, parent) in parts.extends.iter().enumerate() {
            write!(self.buffer, "{}", if i == 0 { " extends " } else { ", " })?;
            if let Some(proj) = &parent.proj_name {
                write!(self.buffer, "{} : ", proj)?;
            }
            self.print_expr(&parent.ty.value)?;
        }
        if parts.ctor.is_some() || !parts.fields.is_empty() {
            write!(self.buffer, " where")?;
            self.increase_indent();
            if let Some(ctor) = parts.ctor {
                writeln!(self.buffer)?;
                self.write_indent();
                if let Some(m) = &ctor.modifier {
                    write!(self.buffer, "{} ", m.keyword())?;
                }
                write!(self.buffer, "{}", ctor.name)?;
                for binder in &ctor.binders {
                    self.print_block_binder(binder)?;
                }
                write!(self.buffer, " ::")?;
            }
            for field in parts.fields {
                writeln!(self.buffer)?;
                self.write_indent();
                self.print_field(field)?;
            }
            self.decrease_indent();
        }
        self.print_deriving(parts.deriving)
    }
    /// Print one field: an explicit field with one name as
    /// `name binders : T := v`, the other fields in their brackets. An
    /// unbracketed field has exactly one name, so `(a b : T)` keeps its
    /// brackets; so does an explicit field whose name the parser would
    /// read as the start of something else at the start of a line
    /// (`deriving C`, `abbrev x …`, `example : T`, `alias a := b`).
    fn print_field(&mut self, field: &FieldDecl) -> fmt::Result {
        let bare = match field.names.as_slice() {
            [name] => !matches!(name.as_str(), "deriving" | "abbrev" | "example" | "alias"),
            _ => false,
        };
        let (open, close) = match field.binder_kind {
            BinderKind::Default if bare => ("", ""),
            BinderKind::Default => ("(", ")"),
            BinderKind::Implicit => ("{", "}"),
            BinderKind::Instance => ("[", "]"),
            BinderKind::StrictImplicit => ("{{", "}}"),
        };
        write!(self.buffer, "{}", open)?;
        if let Some(m) = &field.modifier {
            write!(self.buffer, "{} ", m.keyword())?;
        }
        write!(self.buffer, "{}", field.names.join(" "))?;
        for binder in &field.binders {
            self.print_block_binder(binder)?;
        }
        self.print_opt_type(field.ty.as_ref())?;
        if let Some(default) = &field.default {
            write!(self.buffer, " := ")?;
            self.print_expr(&default.value)?;
        }
        write!(self.buffer, "{}", close)
    }
    /// Print an inductive type (`class inductive` when `is_class`).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn print_inductive_decl(
        &mut self,
        is_class: bool,
        name: &str,
        univ_params: &[String],
        params: &[Binder],
        ty: Option<&Located<SurfaceExpr>>,
        ctors: &[Constructor],
        deriving: &[String],
    ) -> fmt::Result {
        if is_class {
            write!(self.buffer, "class ")?;
        }
        write!(self.buffer, "inductive")?;
        self.print_block_head(name, univ_params, params)?;
        self.print_opt_type(ty)?;
        write!(self.buffer, " where")?;
        self.increase_indent();
        for ctor in ctors {
            writeln!(self.buffer)?;
            self.write_indent();
            self.print_constructor(ctor)?;
        }
        self.decrease_indent();
        self.print_deriving(deriving)
    }
    /// Print `| [modifier] name binders [: T]`.
    fn print_constructor(&mut self, ctor: &Constructor) -> fmt::Result {
        write!(self.buffer, "|")?;
        if let Some(m) = &ctor.modifier {
            write!(self.buffer, " {}", m.keyword())?;
        }
        write!(self.buffer, " {}", ctor.name)?;
        for binder in &ctor.binders {
            self.print_block_binder(binder)?;
        }
        self.print_opt_type(ctor.ty.as_ref())
    }
    /// Print `class abbrev Name params [: T] := P₁, P₂`.
    pub(super) fn print_class_abbrev(
        &mut self,
        name: &str,
        univ_params: &[String],
        params: &[Binder],
        ty: Option<&Located<SurfaceExpr>>,
        parents: &[Located<SurfaceExpr>],
    ) -> fmt::Result {
        write!(self.buffer, "class abbrev")?;
        self.print_block_head(name, univ_params, params)?;
        self.print_opt_type(ty)?;
        write!(self.buffer, " :=")?;
        for (i, parent) in parents.iter().enumerate() {
            write!(self.buffer, "{}", if i == 0 { " " } else { ", " })?;
            self.print_expr(&parent.value)?;
        }
        Ok(())
    }
    /// Print `alias new := old` or `alias ⟨mp, mpr⟩ := old`.
    pub(super) fn print_alias(&mut self, names: &AliasNames, target: &str) -> fmt::Result {
        match names {
            AliasNames::Single(name) => write!(self.buffer, "alias {} := {}", name, target),
            AliasNames::Iff { mp, mpr } => write!(
                self.buffer,
                "alias \u{27E8}{}, {}\u{27E9} := {}",
                mp.as_deref().unwrap_or("_"),
                mpr.as_deref().unwrap_or("_"),
                target
            ),
        }
    }
}
