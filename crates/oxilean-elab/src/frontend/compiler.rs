//! What Lean's compiler checks after a definition is elaborated, as far as OxiLean can tell it.
//!
//! Lean compiles every definition and `example` that is not marked `noncomputable`, and rejects
//! one whose code needs a constant without executable code: `Classical.choice` ("`Classical.choice`
//! not supported by code generator; consider marking definition as `noncomputable`"), an axiom
//! that is no proposition, or a definition marked `noncomputable` ("failed to compile definition,
//! consider marking it as 'noncomputable' because it depends on 'base', which is
//! 'noncomputable'"). OxiLean has no compiler. Where the elaborated value of such a declaration
//! mentions one of those constants, the declaration is the named outcome "OxiLean could not
//! check", never `checked`: Lean's compiler erases proofs and types, which OxiLean does not
//! decide here, so the outcome names the constant and leaves open whether Lean rejects the
//! declaration.

use super::types::{inner_decl, DeclElab};
use crate::elab_decl::PendingDecl;
use oxilean_kernel::{ConstantInfo, Environment, Expr, Name};
use oxilean_parse::Decl;

/// The constant without executable code that the value of `pending` mentions, when the
/// declaration is one Lean compiles (a definition or an `example` not written `noncomputable`).
/// `earlier` are the commands of the file before it; `text` is the file.
pub(super) fn codeless_use(
    env: &Environment,
    earlier: &[DeclElab],
    text: &str,
    decl: &DeclElab,
    pending: &PendingDecl,
) -> Option<Name> {
    let PendingDecl::Definition { val, .. } = pending else {
        return None;
    };
    if !matches!(inner_decl(&decl.surface), Decl::Definition { .. })
        || written_noncomputable(text, decl)
    {
        return None;
    }
    let mut used = Vec::new();
    constants(val, &mut used);
    used.into_iter().find(|n| codeless(env, earlier, text, n))
}

/// The surface text of the named outcome for a declaration whose value mentions `constant`.
pub(super) fn codeless_sentence(name: Option<&str>, constant: &Name) -> String {
    let what = match name {
        Some(n) => format!("`{}`", oxilean_parse::lean_name::to_lean_string(n)),
        None => "this declaration".to_string(),
    };
    format!(
        "OxiLean could not check {what}: its value uses `{constant}`, which has no executable \
         code, and OxiLean does not have Lean's compiler, which rejects a definition not marked \
         `noncomputable` whose code needs such a constant. Lean may reject this declaration"
    )
}

/// Whether `name` has no executable code in Lean: `Classical.choice`, an axiom of this file that
/// is no proposition, or a definition of this file written `noncomputable`.
fn codeless(env: &Environment, earlier: &[DeclElab], text: &str, name: &Name) -> bool {
    if name.to_string() == "Classical.choice" {
        return true;
    }
    let declared_here = earlier
        .iter()
        .find(|d| d.kernel_name.as_ref() == Some(name));
    let Some(d) = declared_here else {
        return false;
    };
    match inner_decl(&d.surface) {
        Decl::Definition { .. } => written_noncomputable(text, d),
        Decl::Axiom { .. } => match env.find(name) {
            Some(info @ ConstantInfo::Axiom(_)) => !is_proposition(env, info.ty()),
            _ => false,
        },
        _ => false,
    }
}

/// Whether `ty` is a proposition (its type is `Prop`); `false` when OxiLean's kernel cannot tell.
fn is_proposition(env: &Environment, ty: &Expr) -> bool {
    let mut tc = oxilean_kernel::TypeChecker::new(env);
    match tc.infer_type(ty) {
        Ok(sort) => matches!(tc.whnf(&sort), Expr::Sort(l) if l.is_zero()),
        Err(_) => false,
    }
}

/// Whether the words of the command before its declaration keyword (its modifiers) include
/// `noncomputable`. The parser drops modifiers, so they are read from the text.
fn written_noncomputable(text: &str, decl: &DeclElab) -> bool {
    let end = decl.name_bytes.map_or(decl.bytes.end, |b| b.start);
    let head = text.get(decl.bytes.start..end).unwrap_or_default();
    for word in head.split_whitespace() {
        match word {
            "noncomputable" => return true,
            "def" | "example" | "abbrev" | "theorem" | "instance" | "opaque" | "axiom" => {
                return false
            }
            _ => {}
        }
    }
    false
}

/// Every constant `e` mentions, in order.
fn constants(e: &Expr, out: &mut Vec<Name>) {
    match e {
        Expr::Const(n, _) => out.push(n.clone()),
        Expr::App(f, a) => {
            constants(f, out);
            constants(a, out);
        }
        Expr::Lam(_, _, t, b) | Expr::Pi(_, _, t, b) => {
            constants(t, out);
            constants(b, out);
        }
        Expr::Let(_, t, v, b) => {
            constants(t, out);
            constants(v, out);
            constants(b, out);
        }
        Expr::Proj(_, _, x) => constants(x, out),
        _ => {}
    }
}
