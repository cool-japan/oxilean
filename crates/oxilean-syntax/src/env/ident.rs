//! **What an identifier of a command denotes** (step S4w, part B, entry S4w-81), for the readers
//! that look at the text of a command and are no elaborator: the class and the types at the head
//! of an instance, the type of a section variable, the targets of an `attribute` command, the
//! function of an `initialize`.
//!
//! An identifier that a macro's template wrote has macro scopes. Lean looks for a constant
//! recorded with it where the macro was DEFINED (`resolveName`, `Lean/Elab/Term/TermElabM.lean`,
//! lines 2315-2325; `preprocessSyntaxAndResolve`, `Lean/ResolveName.lean`, lines 399-409), and
//! resolves the name, scopes included, only where there is none. The port records them for the
//! readers of a definition, of a syntax item and of an alias
//! (`recorded_constants` of [`crate::command::cmd_macro`]). For every other place the answer is
//! that the constants are not known: never those the name has, without its scopes, at the use
//! (real Lean: `p11_template_variable`).

use super::{resolve_global_name, CommandScope, Declarations};
use crate::command::cmd_macro::Denoted;
use crate::command::pdef::decl::recorded_with;
use crate::name::Name;
use crate::syntax::Syntax;

/// The constants the identifier `id` denotes in `scope`, each with the field accesses behind it
/// (none: no constant, a local or an error); `None`: not known.
pub(crate) fn constants_of(
    id: &Syntax,
    decls: &dyn Declarations,
    scope: &CommandScope,
) -> Option<Denoted> {
    let Syntax::Ident(node) = id else {
        return None;
    };
    let resolved =
        |n: &Name| resolve_global_name(decls, &scope.curr_namespace, &scope.open_decls, n);
    #[cfg(feature = "instrument-faults")]
    {
        use crate::command::cmd_macro::planted;
        if planted::is(planted::Fault::TemplateNamesAtTheUse) {
            return Some(resolved(&node.val.erase_macro_scopes()));
        }
    }
    let recorded = recorded_with(node);
    if !recorded.is_empty() {
        return Some(recorded);
    }
    (!node.val.has_macro_scopes()).then(|| resolved(&node.val))
}

/// The one constant `id` denotes, no field access behind it (`realizeGlobalConstNoOverload`);
/// `None`: none, several, or not known.
pub(crate) fn constant_of(
    id: &Syntax,
    decls: &dyn Declarations,
    scope: &CommandScope,
) -> Option<Name> {
    match constants_of(id, decls, scope)?.as_slice() {
        [(c, fields)] if fields.is_empty() => Some(c.clone()),
        _ => None,
    }
}
