//! The `sorry` term in Lean 4.37's form, and its decoder.
//!
//! Lean (`Lean.Meta.mkLabeledSorry`, `Lean/Meta/Sorry.lean`) builds every `sorry` of the source
//! (the term `sorry`, the tactic `sorry`, and the goals `admitGoal` closes after an error) as a
//! *unique, labeled* sorry:
//!
//! ```text
//! sorryAx.{u} (∀ (tag : Lean.Name), T) synthetic `<tag>
//! ```
//!
//! where `synthetic` is `Bool.false` for a `sorry` the user wrote and `Bool.true` for one the
//! elaborator made after an error, and `<tag>` is a `Lean.Name` literal: the source range
//! (`<module>.<line>.<column>.<end line>.<end column>.<UTF-16 column>.<UTF-16 end column>`)
//! followed by the component `_sorry`, made unique by macro scopes. Real Lean's output for
//! `theorem user_term (p : Prop) : p := sorry` in a file `form.lean` (`set_option pp.all true`,
//! kept in the corpus at `handover/tui-1d-work/leancheck/form.out`):
//!
//! ```text
//! sorryAx.{0} (∀ (tag : Lean.Name), p) Bool.false
//!   (Lean.Name.num (… (Lean.Name.str Lean.Name.anonymous "form") 4) 36) 4) 41) 36) 41)
//!     "_sorry") "_@") "form") 368109134) "_hygCtx") "_hyg") 5)
//! ```
//!
//! Two parts are not reproduced (named in the crate's known differences):
//! - numerals: Lean writes each number of the tag as `OfNat.ofNat Nat (nat_lit n) (instOfNatNat
//!   n)`; the prelude has no `OfNat` (no type classes yet), so the tag holds the raw literal `n`;
//! - macro scopes: Lean's scopes carry a hygiene-context hash (`_@.<module>.<hash>._hygCtx._hyg.<n>`)
//!   that only Lean's own name generator produces; OxiLean writes the plain macro-scope form
//!   `_@.<module>._hyg.<n>`, with `n` counted per file. Lean's decoder (`SorryLabelView.decode?`)
//!   accepts both: it strips the macro scopes and reads the range before `_sorry`.

use oxilean_kernel::{BinderInfo, Expr, Level, Literal, Name, Node};
use oxilean_parse::{ByteRange, PositionMap};

/// The source range a `sorry` is labeled with, as Lean's `DeclarationLocation` holds it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SorryLabel {
    /// The main module's name components (`None`: the anonymous module).
    pub module: Option<String>,
    /// Start: 1-based line, 0-based column in characters (Lean's `Position`).
    pub start: (u64, u64),
    /// End, in the same units.
    pub end: (u64, u64),
    /// The start column in UTF-16 code units (Lean's `charUtf16`).
    pub start_utf16: u64,
    /// The end column in UTF-16 code units (Lean's `endCharUtf16`).
    pub end_utf16: u64,
}

impl SorryLabel {
    /// The label of the source bytes `bytes`, in the main module `module`.
    pub fn of_bytes(positions: &PositionMap, bytes: ByteRange, module: Option<&str>) -> Self {
        let (sl, sc) = positions.byte_to_lean_position(bytes.start);
        let (el, ec) = positions.byte_to_lean_position(bytes.end);
        let s16 = positions.byte_to_lsp(bytes.start).character;
        let e16 = positions.byte_to_lsp(bytes.end).character;
        Self {
            module: module.map(str::to_string),
            start: (sl as u64, sc as u64),
            end: (el as u64, ec as u64),
            start_utf16: u64::from(s16),
            end_utf16: u64::from(e16),
        }
    }

    /// The labeled range as UTF-8 bytes of the source of `positions`.
    pub fn to_bytes(&self, positions: &PositionMap) -> ByteRange {
        let at = |(line, col): (u64, u64)| -> usize {
            let line_index = (line.saturating_sub(1)) as usize;
            let Some(start) = positions.line_start_byte(line_index) else {
                return positions.len_bytes();
            };
            let char_start = positions.byte_to_char(start);
            positions.char_to_byte(char_start + col as usize)
        };
        ByteRange {
            start: at(self.start),
            end: at(self.end),
        }
    }
}

/// One component of a hierarchical name literal.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Component {
    Str(String),
    Num(u64),
}

fn c(name: &str) -> Expr {
    Expr::Const(Name::str(name), vec![])
}

fn app(f: Expr, a: Expr) -> Expr {
    Expr::App(Node::new(f), Node::new(a))
}

/// The `Lean.Name` literal of `components` (outermost last).
fn name_literal(components: &[Component]) -> Expr {
    components
        .iter()
        .fold(c("Lean.Name.anonymous"), |acc, comp| match comp {
            Component::Str(s) => app(
                app(c("Lean.Name.str"), acc),
                Expr::Lit(Literal::Str(s.clone())),
            ),
            Component::Num(n) => app(
                app(c("Lean.Name.num"), acc),
                Expr::Lit(Literal::Nat((*n).into())),
            ),
        })
}

/// The components of a module name (`Foo.Bar` → `Foo`, `Bar`).
fn module_components(module: Option<&str>) -> Vec<Component> {
    module
        .map(|m| {
            m.split('.')
                .filter(|s| !s.is_empty())
                .map(|s| Component::Str(s.to_string()))
                .collect()
        })
        .unwrap_or_default()
}

/// Lean's `SorryLabelView.encode` followed by a fresh macro scope: the tag of a sorry labeled
/// `label` (`None`: a ref without a source position), the `scope`-th of the file.
pub fn tag_literal(label: Option<&SorryLabel>, module: Option<&str>, scope: u64) -> Expr {
    let mut comps = Vec::new();
    if let Some(l) = label {
        comps.extend(module_components(l.module.as_deref()));
        for n in [
            l.start.0,
            l.start.1,
            l.end.0,
            l.end.1,
            l.start_utf16,
            l.end_utf16,
        ] {
            comps.push(Component::Num(n));
        }
    }
    comps.push(Component::Str("_sorry".to_string()));
    // Macro scopes: `<name>._@.<main module>._hyg.<scope>`.
    comps.push(Component::Str("_@".to_string()));
    comps.extend(module_components(module));
    comps.push(Component::Str("_hyg".to_string()));
    comps.push(Component::Num(scope));
    name_literal(&comps)
}

/// `sorryAx.{level} (∀ (tag : Lean.Name), ty) synthetic tag`: Lean's unique labeled sorry of
/// type `ty`, where `level` is the universe of `ty` (the level of `∀ tag, ty` is
/// `imax 1 level`, which is `level`). With `level` unknown (`None`, a type that still holds a
/// metavariable) the constant is left without levels, and the declaration elaborator's level
/// inference gives it the level of its first argument once the type is solved.
pub fn mk_unique_sorry(ty: &Expr, level: Option<Level>, synthetic: bool, tag: Expr) -> Expr {
    let lifted = oxilean_kernel::expr_util::lift_loose_bvars(ty, 1, 0);
    let fn_ty = Expr::Pi(
        BinderInfo::Default,
        Name::str("tag"),
        Node::new(c("Lean.Name")),
        Node::new(lifted),
    );
    let flag = if synthetic {
        c("Bool.true")
    } else {
        c("Bool.false")
    };
    let head = Expr::Const(Name::str("sorryAx"), level.into_iter().collect());
    app(app(app(head, fn_ty), flag), tag)
}

/// One `sorryAx` application found in a term.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SorryView {
    /// The type the sorry stands for (the first argument of `sorryAx`; for a unique sorry,
    /// `∀ tag, T`).
    pub ty: Expr,
    /// Whether the elaborator made it after an error (`Bool.true`) rather than the user.
    pub synthetic: bool,
    /// The decoded label, when the tag is a labeled `Lean.Name` literal.
    pub label: Option<SorryLabel>,
    /// The macro scope of the tag (`…._hyg.<n>`), which tells the sorries of a file apart.
    pub scope: Option<u64>,
    /// The placeholder the tag names (`<placeholder tag>._sorry…`), for a sorry OxiLean put
    /// where it cannot build the term yet.
    pub placeholder: Option<super::Placeholder>,
}

fn spine(e: &Expr) -> (&Expr, Vec<&Expr>) {
    let mut args = Vec::new();
    let mut cur = e;
    while let Expr::App(f, a) = cur {
        args.push(a.as_ref());
        cur = f.as_ref();
    }
    args.reverse();
    (cur, args)
}

/// The components of a `Lean.Name` literal (outermost last).
fn components_of(e: &Expr) -> Option<Vec<Component>> {
    let (head, args) = spine(e);
    let Expr::Const(name, _) = head else {
        return None;
    };
    match (name.to_string().as_str(), args.as_slice()) {
        ("Lean.Name.anonymous", []) => Some(Vec::new()),
        ("Lean.Name.str", [pre, Expr::Lit(Literal::Str(s))]) => {
            let mut out = components_of(pre)?;
            out.push(Component::Str(s.clone()));
            Some(out)
        }
        ("Lean.Name.num", [pre, Expr::Lit(Literal::Nat(n))]) => {
            let mut out = components_of(pre)?;
            out.push(Component::Num(n.to_u64()?));
            Some(out)
        }
        _ => None,
    }
}

/// Lean's `SorryLabelView.decode?` on the components of a tag, plus the macro scope.
fn decode(comps: &[Component]) -> (Option<SorryLabel>, Option<u64>) {
    let scope = match comps {
        [.., Component::Str(h), Component::Num(n)] if h == "_hyg" => Some(*n),
        _ => None,
    };
    let Some(at) = comps
        .iter()
        .position(|c| *c == Component::Str("_@".to_string()))
    else {
        return (None, scope);
    };
    let view = &comps[..at];
    let label = match view {
        [module @ .., Component::Num(sl), Component::Num(sc), Component::Num(el), Component::Num(ec), Component::Num(s16), Component::Num(e16), Component::Str(tail)]
            if tail == "_sorry" =>
        {
            let parts: Option<Vec<&str>> = module
                .iter()
                .map(|c| match c {
                    Component::Str(s) => Some(s.as_str()),
                    Component::Num(_) => None,
                })
                .collect();
            parts.map(|p| SorryLabel {
                module: (!p.is_empty()).then(|| p.join(".")),
                start: (*sl, *sc),
                end: (*el, *ec),
                start_utf16: *s16,
                end_utf16: *e16,
            })
        }
        _ => None,
    };
    (label, scope)
}

/// The placeholder a tag names: its first component is a placeholder's tag, followed by `_sorry`.
fn placeholder_of(comps: &[Component]) -> Option<super::Placeholder> {
    let at = comps
        .iter()
        .position(|c| *c == Component::Str("_sorry".to_string()))?;
    super::Placeholder::ALL.into_iter().find(|p| {
        comps[..at]
            .iter()
            .any(|c| *c == Component::Str(p.tag().to_string()))
    })
}

/// The tag of a placeholder `what` made outside a session: `<what tag>._sorry._@._hyg.0`
/// (no source label, scope 0, which no session gives).
pub fn placeholder_tag(what: super::Placeholder) -> Expr {
    name_literal(&[
        Component::Str(what.tag().to_string()),
        Component::Str("_sorry".to_string()),
        Component::Str("_@".to_string()),
        Component::Str("_hyg".to_string()),
        Component::Num(0),
    ])
}

/// Every `sorryAx` application of `e`, outermost first and left to right (Lean's
/// `forEachSorryM`: the arguments of a sorry are not searched, except those it is applied to
/// beyond its own).
pub fn sorries_in(e: &Expr) -> Vec<SorryView> {
    let mut out = Vec::new();
    collect(e, &mut out);
    out
}

fn collect(e: &Expr, out: &mut Vec<SorryView>) {
    match e {
        Expr::App(..) => {
            let (head, args) = spine(e);
            if let Expr::Const(name, _) = head {
                if name.to_string() == "sorryAx" && args.len() >= 2 {
                    let synthetic =
                        matches!(args[1], Expr::Const(b, _) if b.to_string() == "Bool.true");
                    let comps = args.get(2).and_then(|t| components_of(t));
                    let (label, scope) = comps.as_deref().map(decode).unwrap_or((None, None));
                    let placeholder = comps.as_deref().and_then(placeholder_of);
                    out.push(SorryView {
                        ty: args[0].clone(),
                        synthetic,
                        label,
                        scope,
                        placeholder,
                    });
                    for extra in args.iter().skip(3) {
                        collect(extra, out);
                    }
                    return;
                }
            }
            collect(head, out);
            for a in args {
                collect(a, out);
            }
        }
        Expr::Lam(_, _, t, b) | Expr::Pi(_, _, t, b) => {
            collect(t, out);
            collect(b, out);
        }
        Expr::Let(_, t, v, b) => {
            collect(t, out);
            collect(v, out);
            collect(b, out);
        }
        Expr::Proj(_, _, x) => collect(x, out),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn label() -> SorryLabel {
        SorryLabel {
            module: Some("form".to_string()),
            start: (4, 36),
            end: (4, 41),
            start_utf16: 36,
            end_utf16: 41,
        }
    }

    /// The tag of real Lean's `user_term` (leancheck/form.out), apart from the two known
    /// differences: raw literals and the macro scopes without the hygiene-context hash.
    #[test]
    fn tag_has_lean_s_components() {
        let tag = tag_literal(Some(&label()), Some("form"), 5);
        let comps = components_of(&tag).unwrap_or_else(|| panic!("not a name literal"));
        let text: Vec<String> = comps
            .iter()
            .map(|c| match c {
                Component::Str(s) => s.clone(),
                Component::Num(n) => n.to_string(),
            })
            .collect();
        assert_eq!(text.join("."), "form.4.36.4.41.36.41._sorry._@.form._hyg.5");
        assert_eq!(decode(&comps), (Some(label()), Some(5)));
    }

    #[test]
    fn an_unlabeled_tag_decodes_without_a_label() {
        let tag = tag_literal(None, None, 2);
        let comps = components_of(&tag).unwrap_or_else(|| panic!("not a name literal"));
        assert_eq!(decode(&comps), (None, Some(2)));
    }

    #[test]
    fn sorries_are_found_with_their_flag_label_and_scope() {
        let p = Expr::Const(Name::str("p"), vec![]);
        let user = mk_unique_sorry(
            &p,
            Some(Level::zero()),
            false,
            tag_literal(Some(&label()), Some("form"), 1),
        );
        let synthetic = mk_unique_sorry(&p, Some(Level::zero()), true, tag_literal(None, None, 2));
        let both = app(app(c("And.intro"), user), synthetic);
        let found = sorries_in(&both);
        assert_eq!(found.len(), 2);
        assert!(!found[0].synthetic);
        assert_eq!(found[0].label, Some(label()));
        assert_eq!(found[0].scope, Some(1));
        assert!(found[1].synthetic);
        assert_eq!(found[1].scope, Some(2));
        assert!(sorries_in(&p).is_empty());
    }

    #[test]
    fn labels_round_trip_through_bytes_with_wide_characters() {
        // `h𝔸` puts a character outside the BMP before the sorry: the UTF-16 column differs from
        // the character column.
        let src = "theorem t (h𝔸 : p) : p := sorry";
        let positions = PositionMap::new(src);
        let start = src.find("sorry").unwrap_or(0);
        let bytes = ByteRange {
            start,
            end: start + 5,
        };
        let l = SorryLabel::of_bytes(&positions, bytes, None);
        assert_eq!(l.start.0, 1);
        assert_eq!(l.start_utf16, l.start.1 + 1);
        assert_eq!(l.to_bytes(&positions), bytes);
    }
}
