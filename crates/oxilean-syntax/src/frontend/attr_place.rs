//! **Whom an attribute of a command is given to** (step S4w, part B, entry S4w-43), for the
//! readers that take an attribute for one of the constant the command declares: the instances of
//! the toolchain's parser classes ([`super::instances`]) and the hatches of the text evaluation
//! ([`super::text_eval`]).
//!
//! Lean applies the attributes of a `let rec` and of a `where` function to the constant it makes
//! of that function and leaves them in force behind the declaration (`Lean/Elab/LetRec.lean:36-62`,
//! `Lean/Elab/MutualDef.lean:1083-1090`, `Lean/Elab/PreDefinition/Basic.lean:216`); a macro can
//! put a written attribute on any constant; the attribute of a field or a constructor is given to
//! that one. The text beside such an attribute tells neither the constant nor its type.
//!
//! In a THEOREM the attribute is lost with the branch that elaborates the proof
//! (`Lean/Elab/MutualDef.lean:1240`), but not where `Elab.async` is off: the option is not asked,
//! so such a theorem is a cost (real Lean: `p11_attr_where_theorem`,
//! `p11_attr_where_theorem_sync`).

use crate::name::Name;
use crate::syntax::Syntax;

/// The attribute instances of `stx`, each with whether it is one the text gives to a constant
/// the command names. `list`: whether the child of this index of a node is such a list, as the
/// modifiers of a declaration; what a list holds inside another attribute (`attr := ..`) belongs
/// to it, an attribute on a `let rec` in it does not.
pub(crate) fn instances<'s>(
    stx: &'s Syntax,
    list: &dyn Fn(&Syntax, usize) -> bool,
) -> Vec<(&'s Syntax, bool)> {
    let instance = Name::dotted("Lean.Parser.Term.attrInstance");
    let let_rec = Name::dotted("Lean.Parser.Term.letRecDecl");
    let mut out = Vec::new();
    let mut stack = vec![(stx, false)];
    while let Some((t, given)) = stack.pop() {
        if t.is_of_kind(&instance) {
            out.push((t, given));
        }
        let given = given && !t.is_of_kind(&let_rec);
        let children = t.get_args().iter().enumerate().rev();
        stack.extend(children.map(|(i, a)| (a, given || list(t, i))));
    }
    out
}
