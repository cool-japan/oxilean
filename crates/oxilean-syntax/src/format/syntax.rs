//! `Syntax.formatStx` (`Init/Data/Format/Syntax.lean`) and the `ToString` instances that print
//! syntax: `ToString Syntax` (`toString ∘ format`: the formatted tree at the default width) and
//! `ToString (Array α)` (`"#" ++ toString a.toList`, `Init/Data/ToString/Extra.lean`).

use super::pretty::{Format, DEF_WIDTH};
use super::quote::string_quote;
use crate::name::Name;
use crate::syntax::{kinds, Syntax};

/// `formatStx stx maxDepth (showInfo := false)`: `formatStxAux maxDepth false 0 stx`.
pub fn format_stx(stx: &Syntax, max_depth: Option<usize>) -> Format {
    format_stx_aux(max_depth, 0, stx)
}

/// `formatStxAux maxDepth false depth stx`:
///
/// * an atom: `repr val` ([`string_quote`]);
/// * an identifier: `` "`" ++ format val `` (the name's `toString`, escaped: the
///   `[ToString α] : ToFormat α` instance, the one in scope where Lean defines `formatStxAux`);
/// * `missing`: `<missing>`;
/// * a node of `nullKind`: `sbracket` of the children joined by `line` (`..` for children deeper
///   than `maxDepth`);
/// * any other node: `paren` of the kind with the prefix `Lean.Parser` removed
///   (`kind.replacePrefix `Lean.Parser Name.anonymous`) and the children, joined by `line`.
fn format_stx_aux(max_depth: Option<usize>, depth: usize, stx: &Syntax) -> Format {
    match stx {
        Syntax::Atom(a) => Format::text(string_quote(&a.val)),
        Syntax::Ident(i) => Format::text("`").append(Format::text(i.val.to_string())),
        Syntax::Missing => Format::text("<missing>"),
        Syntax::Node(n) => {
            let depth = depth + 1;
            let elided = !n.args.is_empty() && depth > max_depth.unwrap_or(depth);
            if &n.kind == kinds::null() {
                Format::sbracket(if elided {
                    Format::text("..")
                } else {
                    Format::join_sep(
                        n.args
                            .iter()
                            .map(|a| format_stx_aux(max_depth, depth, a))
                            .collect(),
                        &Format::Line,
                    )
                })
            } else {
                let shorter = n
                    .kind
                    .replace_prefix(&Name::from_parts(&["Lean", "Parser"]), &Name::anonymous());
                let mut items = vec![Format::text(shorter.to_string())];
                if elided {
                    items.push(Format::text(".."));
                } else {
                    items.extend(n.args.iter().map(|a| format_stx_aux(max_depth, depth, a)));
                }
                Format::paren(Format::join_sep(items, &Format::Line))
            }
        }
    }
}

/// `toString stx` (`instance : ToString Syntax := ⟨@toString Format _ ∘ format⟩`): the
/// formatted tree printed with `Format.pretty` at width [`DEF_WIDTH`], indentation 0, column 0.
pub fn syntax_to_string(stx: &Syntax) -> String {
    format_stx(stx, None).pretty(DEF_WIDTH, 0, 0)
}

/// `toString xs` for `xs : Array Syntax`: `"#" ++ List.toString xs.toList`, that is `#[]` or
/// `#[` + the elements' [`syntax_to_string`] separated by `, ` + `]`. Each element is
/// printed on its own (its lines are broken at width 120 from column 0, whatever precedes it).
pub fn syntax_array_to_string(xs: &[Syntax]) -> String {
    let items: Vec<String> = xs.iter().map(syntax_to_string).collect();
    format!("#[{}]", items.join(", "))
}
