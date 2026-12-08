//! The expressions of a declaration and the tactic blocks in them.

use super::types::{Binder, Decl, Located, SurfaceExpr};
use crate::tactic_parser::block::term_blocks;
use crate::tactic_parser::TacticBlock;

impl Decl {
    /// The expressions written in this declaration, in source order: binder types, types,
    /// values, `where` clauses, structure and class field types and defaults, constructor
    /// types, instance methods; for `namespace`, `section`, `mutual` and attributed
    /// declarations the expressions of the declarations inside.
    pub fn exprs(&self) -> Vec<&Located<SurfaceExpr>> {
        let mut out = Vec::new();
        self.collect_exprs(&mut out);
        out.sort_by_key(|e| e.span.start);
        out
    }

    fn collect_exprs<'a>(&'a self, out: &mut Vec<&'a Located<SurfaceExpr>>) {
        fn binders<'a>(bs: &'a [Binder], out: &mut Vec<&'a Located<SurfaceExpr>>) {
            out.extend(bs.iter().filter_map(|b| b.ty.as_deref()));
        }
        match self {
            Decl::Axiom {
                binders: bs, ty, ..
            } => {
                binders(bs, out);
                out.push(ty);
            }
            Decl::Definition {
                binders: bs,
                ty,
                val,
                where_clauses,
                ..
            } => {
                binders(bs, out);
                out.extend(ty.iter());
                out.push(val);
                for clause in where_clauses {
                    binders(&clause.params, out);
                    out.extend(clause.ty.iter());
                    out.push(&clause.val);
                }
            }
            Decl::Theorem {
                binders: bs,
                ty,
                proof,
                where_clauses,
                ..
            } => {
                binders(bs, out);
                out.push(ty);
                out.push(proof);
                for clause in where_clauses {
                    binders(&clause.params, out);
                    out.extend(clause.ty.iter());
                    out.push(&clause.val);
                }
            }
            Decl::Inductive {
                params,
                indices,
                ty,
                ctors,
                ..
            } => {
                binders(params, out);
                binders(indices, out);
                out.extend(ty.iter());
                for ctor in ctors {
                    binders(&ctor.binders, out);
                    out.extend(ctor.ty.iter());
                }
            }
            Decl::Structure {
                params,
                ty,
                extends,
                ctor,
                fields,
                ..
            }
            | Decl::ClassDecl {
                params,
                ty,
                extends,
                ctor,
                fields,
                ..
            } => {
                binders(params, out);
                out.extend(ty.iter());
                out.extend(extends.iter().map(|p| &p.ty));
                if let Some(ctor) = ctor {
                    binders(&ctor.binders, out);
                }
                for field in fields {
                    binders(&field.binders, out);
                    out.extend(field.ty.iter());
                    out.extend(field.default.iter());
                }
            }
            Decl::InstanceDecl {
                binders: bs,
                priority,
                ty,
                val,
                defs,
                ..
            } => {
                binders(bs, out);
                out.extend(priority.as_deref());
                out.push(ty);
                out.extend(val.iter());
                out.extend(defs.iter().map(|(_, e)| e));
            }
            Decl::Namespace { decls, .. }
            | Decl::SectionDecl { decls, .. }
            | Decl::Mutual { decls } => {
                for decl in decls {
                    decl.value.collect_exprs(out);
                }
            }
            Decl::Attribute { decl, .. } => decl.value.collect_exprs(out),
            Decl::Variable { binders: bs } => binders(bs, out),
            Decl::Include { targets, .. } => binders(targets, out),
            Decl::HashCmd { arg, .. } => out.push(arg),
            Decl::ClassAbbrev {
                params,
                ty,
                parents,
                ..
            } => {
                binders(params, out);
                out.extend(ty.iter());
                out.extend(parents.iter());
            }
            Decl::Import { .. }
            | Decl::Open { .. }
            | Decl::Derive { .. }
            | Decl::NotationDecl { .. }
            | Decl::Universe { .. }
            | Decl::AttributeCommand { .. }
            | Decl::Alias { .. } => {}
        }
    }

    /// The `by` blocks of this declaration that are not inside another `by` block, in source
    /// order (the blocks nested in a block are reached through it:
    /// [`TacticBlock::tactics`], [`TacticBlock::nested_blocks`]).
    pub fn tactic_blocks(&self) -> Vec<&TacticBlock> {
        let mut out = Vec::new();
        for expr in self.exprs() {
            term_blocks(expr, &mut out);
        }
        out
    }
}
