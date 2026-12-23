//! **Kind and declaration names** of syntax commands (C-b): `mkNameFromParserSyntax`,
//! `mkUnusedBaseName`, the conflict loop of `elabSyntax`, private names, `isAtomLikeSyntax` and
//! `registerNamePrefixes`.

use super::env::CommandEnv;
use super::lit::{capitalize, trim_ascii};
use super::stx_macros::stx_kinds;
use crate::env::mk_private_name as mk_private_name_core;
use crate::name::{Name, NameView};
use crate::syntax::lit::is_str_lit;
use crate::syntax::{kinds, Syntax};
use crate::token::classes::is_whitespace;

fn private_header() -> Name {
    Name::mk_simple("_private")
}

/// `isPrivatePrefix` (`Lean/PrivateName.lean`): `_private.<module>.0`.
fn is_private_prefix(n: &Name) -> bool {
    fn go(n: &Name) -> bool {
        *n == private_header()
            || match n.view() {
                NameView::Str(p, _) => go(p),
                _ => false,
            }
    }
    match n.view() {
        NameView::Num(p, 0) => go(p),
        _ => false,
    }
}

/// `isPrivateName` (`Lean/PrivateName.lean`).
pub fn is_private_name(n: &Name) -> bool {
    match n.view() {
        NameView::Str(p, _) => is_private_name(p),
        NameView::Num(p, _) => is_private_prefix(n) || is_private_name(p),
        NameView::Anonymous => false,
    }
}

/// `privateToUserName` (`Lean/PrivateName.lean`): the name without its private prefix.
pub fn private_to_user_name(n: &Name) -> Name {
    fn aux(n: &Name) -> Name {
        match n.view() {
            NameView::Str(p, s) => Name::mk_str(&aux(p), s),
            NameView::Num(p, i) => {
                if is_private_prefix(n) {
                    Name::anonymous()
                } else {
                    Name::mk_num(&aux(p), i)
                }
            }
            NameView::Anonymous => Name::anonymous(),
        }
    }
    if is_private_name(n) {
        aux(n)
    } else {
        n.clone()
    }
}

/// `mkPrivateName env n` (`Lean/Modifiers.lean`): `_private.<mainModule>.0 ++
/// privateToUserName n`.
pub fn mk_private_name(main_module: &Name, n: &Name) -> Name {
    mk_private_name_core(main_module, &private_to_user_name(n))
}

/// `Macro.hasDecl` of the command elaborator (`Lean/Elab/Util.lean`, line 197): the private
/// or the public form of the name is declared (exporting off).
pub fn has_decl(env: &dyn CommandEnv, n: &Name) -> bool {
    env.contains(&mk_private_name(env.main_module(), n)) || env.contains(&private_to_user_name(n))
}

/// The `visit` of `mkNameFromParserSyntax` (`Lean/Elab/Syntax.lean`, lines 338-353).
fn visit(stx: &Syntax, acc: &mut String) {
    if let Some(val) = is_str_lit(stx) {
        let mapped: String = trim_ascii(&val)
            .chars()
            .map(|c| if is_whitespace(c) { '_' } else { c })
            .collect();
        acc.push_str(&capitalize(&mapped));
        return;
    }
    if let Syntax::Node(node) = stx {
        let k = stx_kinds();
        if node.kind == k.cat {
            acc.push('_');
        } else if node.kind == k.unicode_atom && node.args.len() > 1 {
            // In `unicode(" ≥ ", " >= ")` only `" ≥ "` is visited.
            visit(&node.args[1], acc);
        } else {
            for arg in &node.args {
                visit(arg, acc);
            }
        }
    }
}

/// The text `mkNameFromParserSyntax` builds before `mkUnusedBaseName`: the category's last
/// string component (`appendCatName`) followed by the visited items.
pub fn parser_syntax_text(cat_name: &Name, stx: &Syntax) -> String {
    let mut acc = String::new();
    visit(stx, &mut acc);
    match cat_name.view() {
        NameView::Str(_, s) => format!("{s}{acc}"),
        _ => acc,
    }
}

/// `mkUnusedBaseName` (`Lean/Elab/Util.lean`, line 230).
///
/// Step S4v (findings A-F4, B-F2): the name it accepts as free is a conclusion from absence
/// ([`crate::env::generated::AbsentSite::KindName`]): a constant Lean generated under that name
/// (`instFoo5` of an `instance : Foo5`) makes Lean take the next index.
pub fn mk_unused_base_name(env: &dyn CommandEnv, base: &Name) -> Name {
    let ns = env.curr_namespace();
    let free = |name: &Name| {
        let full = ns.append(name);
        let free = !has_decl(env, &full);
        if free {
            note_kind_name_absent(env, &full);
        }
        free
    };
    if free(base) {
        return base.clone();
    }
    let mut idx: u64 = 1;
    loop {
        let name = base.append_index_after(idx);
        if free(&name) {
            return name;
        }
        idx += 1;
    }
}

/// Step S4v: a generated kind name taken as free is told to the environment.
fn note_kind_name_absent(env: &dyn CommandEnv, full: &Name) {
    if let Some(d) = env.declarations() {
        d.note_absent(full, crate::env::generated::AbsentSite::KindName);
    }
}

/// `mkNameFromParserSyntax catName stx` (`Lean/Elab/Syntax.lean`, line 335).
pub fn mk_name_from_parser_syntax(env: &dyn CommandEnv, cat_name: &Name, stx: &Syntax) -> Name {
    mk_unused_base_name(env, &Name::mk_simple(&parser_syntax_text(cat_name, stx)))
}

/// The name of an unnamed `syntax` command (`elabSyntax`, lines 451-461): the base name, then
/// the loop that avoids `fullName` and its private form.
pub fn syntax_generated_name(env: &dyn CommandEnv, cat_name: &Name, stx: &Syntax) -> Name {
    let base = mk_name_from_parser_syntax(env, cat_name, stx);
    let mut name = base.clone();
    let mut i: u64 = 1;
    loop {
        let full = env.curr_namespace().append(&name);
        if !(env.contains(&full) || env.contains(&mk_private_name(env.main_module(), &full))) {
            note_kind_name_absent(env, &full);
            return name;
        }
        name = base.append_index_after(i);
        i += 1;
    }
}

/// `isAtomLikeSyntax` (`Lean/Elab/Syntax.lean`, line 368).
pub fn is_atom_like_syntax(stx: &Syntax) -> bool {
    let k = stx_kinds();
    let kind = stx.get_kind();
    if kind == *kinds::null() {
        let last = stx.get_num_args().saturating_sub(1);
        is_atom_like_syntax(stx.get_arg(0)) && is_atom_like_syntax(stx.get_arg(last))
    } else if kind == *kinds::choice() {
        is_atom_like_syntax(stx.get_arg(0))
    } else if kind == k.paren {
        is_atom_like_syntax(stx.get_arg(1))
    } else {
        kind == k.atom
    }
}

/// `isNamespaceName` (`Lean/AddDecl.lean`).
fn is_namespace_name(n: &Name) -> bool {
    match n.view() {
        NameView::Str(p, _) => p.is_anonymous() || is_namespace_name(p),
        _ => false,
    }
}

/// `registerNamePrefixes` (`Lean/AddDecl.lean`): the namespaces a declaration registers, the
/// innermost first.
pub fn name_prefixes(decl: &Name) -> Vec<Name> {
    let name = private_to_user_name(decl);
    let mut out = Vec::new();
    match name.view() {
        NameView::Str(_, s) if s.starts_with('_') => return out,
        NameView::Str(..) => {}
        _ => return out,
    }
    let mut current = name;
    while let NameView::Str(p, _) = current.view() {
        if !is_namespace_name(p) {
            break;
        }
        out.push(p.clone());
        current = p.clone();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_names_round_trip() {
        let module = Name::dotted("A.B");
        let p = mk_private_name(&module, &Name::dotted("x.y"));
        assert_eq!(p.to_string(), "_private.A.B.0.x.y");
        assert!(is_private_name(&p));
        assert_eq!(private_to_user_name(&p), Name::dotted("x.y"));
        assert_eq!(mk_private_name(&module, &p), p);
        assert!(!is_private_name(&Name::dotted("x.y")));
    }

    #[test]
    fn prefixes_are_registered_as_lean_does() {
        assert_eq!(
            name_prefixes(&Name::dotted("A.B.c")),
            vec![Name::dotted("A.B"), Name::dotted("A")]
        );
        assert!(name_prefixes(&Name::dotted("A._c")).is_empty());
        assert!(name_prefixes(&Name::mk_num(&Name::dotted("A"), 1)).is_empty());
    }
}
