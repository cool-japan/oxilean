//! Normalization of every declaration kind.
//!
//! [`normalize_lean4_to_oxilean`] was written for the statements of
//! `theorem`, `lemma`, `def` and `axiom`. The other kinds are made of the
//! same parts — a name, binders, a type — so each part is normalized as the
//! corresponding part of a `def` and the declaration is put together again
//! with its own keyword:
//!
//! - `abbrev`, `opaque`, `example`, `instance`: one statement;
//! - `structure`, `class`: the header, each parent and each field;
//! - `inductive`: the header and each constructor;
//! - `alias`: the names.
//!
//! The input is the one-line form written by the extractor
//! ([`super::extract`], [`super::extract_blocks`]).

use super::normalize::normalize_lean4_to_oxilean;
use super::normalize_2::find_top_level_assign;
use super::scan::{
    bracket_groups, first_word, is_ident_char, is_opener, split_top_level, starts_with_word,
    top_level_assign, top_level_colon, top_level_word,
};

/// Name given to a declaration that has none while it is normalized.
const ANONYMOUS: &str = "oxileanAnonymousDecl";

/// Type given to a declaration that has none while it is normalized.
const NO_TYPE: &str = "OxileanNoType";

/// What the extractor and the normalizer put in place of a body.
const BODY: &str = ":= sorry";

/// Normalize one extracted declaration of any kind.
///
/// A declaration this module cannot take apart is returned as extracted, so
/// that it is parsed as written instead of being counted as parsed.
pub(super) fn normalize_statement(src: &str) -> String {
    let text = src.trim();
    taken_apart(text).unwrap_or_else(|| text.to_string())
}

/// The normalized declaration, or `None` when its parts cannot be told
/// apart — a header without a name, a field outside a bracket group, and
/// so on.
pub(super) fn taken_apart(text: &str) -> Option<String> {
    let (keyword, rest) = first_word(text);
    let normalized = match keyword {
        "abbrev" => abbrev(rest),
        "opaque" => statement(rest).map(|s| format!("{keyword} {s}")),
        "example" => example(rest),
        "instance" => instance(rest),
        "alias" => alias(rest),
        "structure" => structure("structure", rest),
        "class" => class(rest),
        "inductive" => inductive("inductive", rest),
        _ => Some(normalize_lean4_to_oxilean(text)),
    }?;
    // Only an `axiom` and an `opaque` constant may come without a body. The
    // statement normalizer always writes one, so it is taken off again.
    let without_value = matches!(keyword, "axiom" | "opaque")
        && !text.ends_with(BODY)
        && top_level_assign(text).is_none();
    if without_value {
        if let Some(without) = normalized.trim_end().strip_suffix(BODY) {
            return Some(without.trim_end().to_string());
        }
    }
    Some(normalized)
}

/// Normalize `signature` — a name, binders, a type, and `:= sorry` when
/// there is a body — as the statement of a `def`. Returns what follows the
/// keyword.
fn statement(signature: &str) -> Option<String> {
    let normalized = normalize_lean4_to_oxilean(&format!("def {signature}"));
    normalized
        .strip_prefix("def ")
        .map(|rest| rest.trim().to_string())
}

/// `text` without a trailing `:= sorry`.
fn without_body(text: &str) -> Option<&str> {
    text.trim_end().strip_suffix(BODY).map(str::trim_end)
}

/// The identifier `name` as the normalizer writes a declaration name.
fn identifier(name: &str) -> Option<String> {
    let name = name.trim();
    if name == "_" {
        return Some(name.to_string());
    }
    let normalized = statement(&format!("{name} {BODY}"))?;
    let name = without_body(&normalized)?.trim();
    (!name.is_empty() && !name.contains(char::is_whitespace)).then(|| name.to_string())
}

/// The type `ty` as the normalizer writes the type of a `def`.
fn type_expr(ty: &str) -> Option<String> {
    let normalized = statement(&format!("{ANONYMOUS} : {ty} {BODY}"))?;
    let rest = normalized.strip_prefix(ANONYMOUS)?.trim_start();
    let ty = without_body(rest.strip_prefix(':')?)?.trim();
    (!ty.is_empty()).then(|| ty.to_string())
}

/// The name at the start of `text` and what follows it. The name ends at
/// white space, at a bracket or at `:`.
fn leading_name(text: &str) -> (&str, &str) {
    let text = text.trim_start();
    let end = text
        .find(|c: char| c.is_whitespace() || "([{\u{2983}:".contains(c))
        .unwrap_or(text.len());
    // `Foo.{u}` carries its universe parameters with the name.
    let end = if text[end..].starts_with('{') && text[..end].ends_with('.') {
        text[end..]
            .find('}')
            .map_or(text.len(), |close| end + close + 1)
    } else {
        end
    };
    (&text[..end], text[end..].trim_start())
}

/// `abbrev name binders [: type] := sorry`, normalized like a `def`.
///
/// A head with binders but no type keeps its binders as a `fun` around the
/// value (`abbrev Writer ω := sorry` is `abbrev Writer := fun ω -> sorry`),
/// which is what the head means. A head with an instance binder or a
/// binder with a default value is left to the statement normalizer as
/// before: a `fun` takes neither (the parser's `fun` binders have no
/// anonymous instance form, and Lean's `fun` has no default values).
fn abbrev(rest: &str) -> Option<String> {
    let assign = top_level_assign(rest)?;
    let head = rest[..assign].trim();
    let (name, binders) = leading_name(head);
    let untyped_head = top_level_colon(head).is_none() && !binders.is_empty();
    if untyped_head && !binders.contains('[') && !binders.contains(":=") {
        let value = rest[assign + 2..].trim();
        if value != "sorry" {
            return None;
        }
        return Some(format!(
            "abbrev {} := fun {} -> sorry",
            declaration_name(name)?,
            binder_list(binders)?
        ));
    }
    statement(rest).map(|s| format!("abbrev {s}"))
}

/// `example binders : type := sorry`.
fn example(rest: &str) -> Option<String> {
    let normalized = statement(&format!("{ANONYMOUS} {rest}"))?;
    let rest = normalized.strip_prefix(ANONYMOUS)?;
    Some(format!("example{rest}"))
}

/// `instance (priority := p)? name? binders : type := sorry`.
fn instance(rest: &str) -> Option<String> {
    let mut rest = rest.trim_start();
    let mut head = String::from("instance");
    if rest.starts_with("(priority") {
        let groups_end = rest.find(')')? + 1;
        let groups = bracket_groups(&rest[..groups_end])?;
        let (_, inner, _) = groups.first()?;
        let (_, value) = inner.split_once(":=")?;
        head.push_str(&format!(" (priority := {})", value.trim()));
        rest = rest[groups_end..].trim_start();
    }
    let named = !rest.starts_with(['(', '{', '[', '\u{2983}', ':']);
    if named {
        let normalized = statement(rest)?;
        Some(format!("{head} {normalized}"))
    } else {
        let normalized = statement(&format!("{ANONYMOUS} {rest}"))?;
        let rest = normalized.strip_prefix(ANONYMOUS)?;
        Some(format!("{head}{rest}"))
    }
}

/// `alias new := old` and `alias ⟨forward, backward⟩ := old`.
fn alias(rest: &str) -> Option<String> {
    let assign = top_level_assign(rest)?;
    let (new, old) = (rest[..assign].trim(), rest[assign + 2..].trim());
    let old = identifier(old)?;
    match new.strip_prefix('\u{27E8}') {
        Some(inner) => {
            let inner = inner.strip_suffix('\u{27E9}')?;
            let names: Option<Vec<String>> = inner.split(',').map(identifier).collect();
            Some(format!(
                "alias \u{27E8}{}\u{27E9} := {old}",
                names?.join(", ")
            ))
        }
        None => Some(format!("alias {} := {old}", identifier(new)?)),
    }
}

/// The header of a `structure`, `class` or `inductive`: the name with its
/// universe parameters and binders, and the result type if one is written.
fn header(text: &str) -> Option<String> {
    let (name, signature) = leading_name(text);
    let (binders, sort) = match top_level_colon(signature) {
        Some(colon) => (&signature[..colon], Some(signature[colon + 1..].trim())),
        None => (signature, None),
    };
    let mut out = declaration_name(name)?;
    let binders = binder_list(binders)?;
    // The parser reads `{u}` / `{u, v}` right after a block name as
    // OxiLean's universe list. A Lean 4 implicit binder in that place
    // (`structure IsIdeal {P} …`) is spelled with an empty universe list
    // in front, `IsIdeal.{} {P}`, as the parser's own printer writes it, so
    // that it stays a binder.
    if !name.contains(".{") && first_group_reads_as_universes(&binders) {
        out.push_str(".{}");
    }
    if !binders.is_empty() {
        out.push(' ');
        out.push_str(&binders);
    }
    if let Some(sort) = sort {
        out.push_str(" : ");
        out.push_str(&type_expr(sort)?);
    }
    Some(out)
}

/// Whether the first binder group of `binders` is `{x}` — one name in
/// braces, no type — which right after a block name would be read as a
/// universe list.
fn first_group_reads_as_universes(binders: &str) -> bool {
    let Some(first) = split_top_level(binders.trim(), ' ')
        .into_iter()
        .find(|p| !p.is_empty())
    else {
        return false;
    };
    match first
        .strip_prefix('{')
        .and_then(|rest| rest.strip_suffix('}'))
    {
        Some(inner) => {
            !inner.is_empty()
                && !inner.starts_with('{')
                && inner.chars().all(|c| is_ident_char(c) || c == '.')
        }
        None => false,
    }
}

/// A declaration name with its universe parameters: `Foo.{u, v}` keeps
/// them in Lean's form, each part normalized like a name.
fn declaration_name(name: &str) -> Option<String> {
    match name.split_once(".{") {
        Some((base, universes)) => {
            let universes = universes.strip_suffix('}')?;
            let universes: Option<Vec<String>> =
                universes.split(',').map(|u| identifier(u.trim())).collect();
            Some(format!(
                "{}.{{{}}}",
                identifier(base)?,
                universes?.join(", ")
            ))
        }
        None => identifier(name),
    }
}

/// A list of binders — bracket groups and bare names — each normalized on
/// its own and kept with its bracket: `(a b : A)`, `{a : A}`, `[C a]`,
/// `[inst : C a]`, `⦃a : A⦄` (written `{{a : A}}`), `{i j}`, `x`.
fn binder_list(text: &str) -> Option<String> {
    let mut out = Vec::new();
    for piece in split_top_level(text.trim(), ' ') {
        if piece.is_empty() {
            continue;
        }
        if !piece.starts_with(is_opener) {
            out.push(identifier(piece)?);
            continue;
        }
        let groups = bracket_groups(piece)?;
        let [(open, inner, close)] = groups.as_slice() else {
            return None;
        };
        let (open, close) = match (open, close) {
            ('(', ')') => ("(", ")"),
            ('{', '}') => ("{", "}"),
            ('[', ']') => ("[", "]"),
            ('\u{2983}', '\u{2984}') => ("{{", "}}"),
            _ => return None,
        };
        // `names : type`, with a default value in an explicit binder
        // (`(h : P := by simp)`); a default is a value, so it is `sorry`
        // like every other default value (see the module documentation).
        let named = top_level_colon(inner).filter(|&colon| is_name_list(&inner[..colon]));
        let inside = match named {
            Some(colon) => {
                let names = names(&inner[..colon])?;
                let rest = &inner[colon + 1..];
                match find_top_level_assign(rest) {
                    Some(assign) if open == "(" => {
                        format!("{names} : {} := sorry", type_expr(rest[..assign].trim())?)
                    }
                    Some(_) => return None,
                    None => format!("{names} : {}", type_expr(rest.trim())?),
                }
            }
            // `[C a]`: an anonymous instance binder.
            None if open == "[" => type_expr(inner)?,
            // `{i j}`: names without a type.
            None if is_name_list(inner) => names(inner)?,
            None => return None,
        };
        out.push(format!("{open}{inside}{close}"));
    }
    Some(out.join(" "))
}

/// Whether `text` is one or more white-space separated names.
fn is_name_list(text: &str) -> bool {
    let mut words = text.split_whitespace().peekable();
    words.peek().is_some()
        && words.all(|w| {
            w.chars()
                .all(|c| is_ident_char(c) || c == '.' || c == '\u{AB}' || c == '\u{BB}')
        })
}

/// White-space separated names, each normalized.
fn names(text: &str) -> Option<String> {
    let names: Option<Vec<String>> = text.split_whitespace().map(identifier).collect();
    let names = names?;
    (!names.is_empty()).then(|| names.join(" "))
}

/// A parent of a structure: `Parent args` or `toParent : Parent args`.
fn parent(text: &str) -> Option<String> {
    match top_level_colon(text) {
        Some(colon) => Some(format!(
            "{} : {}",
            identifier(&text[..colon])?,
            type_expr(text[colon + 1..].trim())?
        )),
        None => type_expr(text),
    }
}

/// The inside of one bracketed field:
/// `[modifier] names binders : type := sorry`.
///
/// The field's own `:=` is told from one owned by a `let` / `have` in the
/// type (`letI I := v; T`) as the statement normalizer does.
fn field(inner: &str) -> Option<String> {
    let (signature, default) = match find_top_level_assign(inner) {
        Some(assign) => (inner[..assign].trim(), Some(inner[assign + 2..].trim())),
        None => (inner.trim(), None),
    };
    let (lhs, ty) = match top_level_colon(signature) {
        Some(colon) => (
            signature[..colon].trim(),
            Some(signature[colon + 1..].trim()),
        ),
        None => (signature, None),
    };
    let (modifier, lhs) = split_modifier(lhs);
    // The names come first; binders, if any, start at the first bracket.
    let binders_at = lhs.find(['(', '{', '[', '\u{2983}']).unwrap_or(lhs.len());
    let mut out = modifier.map(|m| format!("{m} ")).unwrap_or_default();
    out.push_str(&names(&lhs[..binders_at])?);
    let binders = binder_list(&lhs[binders_at..])?;
    if !binders.is_empty() {
        out.push(' ');
        out.push_str(&binders);
    }
    if let Some(ty) = ty {
        out.push_str(" : ");
        out.push_str(&type_expr(ty)?);
    }
    match default {
        Some("sorry") => out.push_str(" := sorry"),
        Some(_) => return None,
        None => {}
    }
    Some(out)
}

/// A leading `private` / `protected` and the rest.
fn split_modifier(text: &str) -> (Option<&str>, &str) {
    for modifier in ["private", "protected"] {
        if starts_with_word(text, modifier) {
            return (Some(modifier), text[modifier.len()..].trim_start());
        }
    }
    (None, text)
}

/// A `deriving` clause: the class names are kept as written.
fn deriving_clause(text: &str) -> Option<String> {
    let classes = text.strip_prefix("deriving")?.trim();
    let names: Vec<&str> = classes.split(',').map(str::trim).collect();
    let valid = names
        .iter()
        .all(|n| !n.is_empty() && !n.contains(char::is_whitespace));
    valid.then(|| format!("deriving {}", names.join(", ")))
}

/// Split a trailing `deriving` clause off `text`.
fn split_deriving(text: &str) -> (&str, Option<&str>) {
    match top_level_word(text, "deriving") {
        Some(at) => (text[..at].trim_end(), Some(text[at..].trim())),
        None => (text, None),
    }
}

/// `structure` / `class`:
/// `Name binders : Sort extends parents where Ctor :: (field) … deriving …`.
fn structure(keyword: &str, rest: &str) -> Option<String> {
    let (rest, deriving) = split_deriving(rest);
    let (head, body) = match top_level_word(rest, "where") {
        Some(at) => (rest[..at].trim(), Some(rest[at + "where".len()..].trim())),
        None => (rest.trim(), None),
    };
    let (signature, parents) = match top_level_word(head, "extends") {
        Some(at) => (head[..at].trim(), Some(head[at + "extends".len()..].trim())),
        None => (head, None),
    };
    let mut out = format!("{keyword} {}", header(signature)?);
    if let Some(parents) = parents {
        let parents: Option<Vec<String>> = split_top_level(parents, ',')
            .into_iter()
            .map(parent)
            .collect();
        out.push_str(" extends ");
        out.push_str(&parents?.join(", "));
    }
    if let Some(body) = body {
        out.push_str(" where");
        let mut fields = body;
        // The constructor, `[modifier] mk binders ::`, comes before the
        // fields; its binders name the parameters whose kind it changes
        // (`toLp (p) ::`). A `::` further on belongs to a field's type.
        if let Some(at) = fields.find("::") {
            let (modifier, head) = split_modifier(fields[..at].trim());
            let binders_at = head.find(is_opener).unwrap_or(head.len());
            let name = head[..binders_at].trim_end();
            if !name.is_empty() && !name.contains(char::is_whitespace) {
                if let Some(binders) = binder_list(&head[binders_at..]) {
                    let modifier = modifier.map(|m| format!("{m} ")).unwrap_or_default();
                    out.push_str(&format!(" {modifier}{}", identifier(name)?));
                    if !binders.is_empty() {
                        out.push(' ');
                        out.push_str(&binders);
                    }
                    out.push_str(" ::");
                    fields = fields[at + 2..].trim_start();
                }
            }
        }
        for (open, inner, close) in bracket_groups(fields)? {
            // A strict-implicit field `⦃f : T⦄` is written `{{f : T}}`, as
            // a strict-implicit binder is (see `binder_list`).
            let (open, close) = match (open, close) {
                ('\u{2983}', '\u{2984}') => ("{{".to_string(), "}}".to_string()),
                _ => (open.to_string(), close.to_string()),
            };
            out.push_str(&format!(" {open}{}{close}", field(inner)?));
        }
    }
    if let Some(deriving) = deriving {
        out.push(' ');
        out.push_str(&deriving_clause(deriving)?);
    }
    Some(out)
}

/// `class`, `class inductive` and `class abbrev`.
fn class(rest: &str) -> Option<String> {
    if starts_with_word(rest, "inductive") {
        return inductive("class inductive", rest["inductive".len()..].trim_start());
    }
    if starts_with_word(rest, "abbrev") {
        // `class abbrev Name binders : Sort := Parent, Parent`.
        let rest = rest["abbrev".len()..].trim_start();
        let assign = top_level_assign(rest)?;
        let parents: Option<Vec<String>> = split_top_level(&rest[assign + 2..], ',')
            .into_iter()
            .map(type_expr)
            .collect();
        return Some(format!(
            "class abbrev {} := {}",
            header(rest[..assign].trim())?,
            parents?.join(", ")
        ));
    }
    structure("class", rest)
}

/// One constructor: `[modifier] name binders [: type]`; binders may be
/// bare names (`refl x : R x x`).
fn constructor(text: &str) -> Option<String> {
    let (lhs, ty) = match top_level_colon(text) {
        Some(colon) => (text[..colon].trim(), Some(text[colon + 1..].trim())),
        None => (text.trim(), None),
    };
    let (modifier, lhs) = split_modifier(lhs);
    let (name, binders) = leading_name(lhs);
    let mut out = modifier.map(|m| format!("{m} ")).unwrap_or_default();
    out.push_str(&identifier(name)?);
    let binders = binder_list(binders)?;
    if !binders.is_empty() {
        out.push(' ');
        out.push_str(&binders);
    }
    if let Some(ty) = ty {
        out.push_str(" : ");
        out.push_str(&type_expr(ty)?);
    }
    Some(out)
}

/// `inductive Name binders : type where | ctor … | ctor … deriving …`.
fn inductive(keyword: &str, rest: &str) -> Option<String> {
    let (rest, deriving) = split_deriving(rest);
    let mut pieces = split_top_level(rest, '|').into_iter();
    let head = pieces.next()?;
    let (head, has_where) = match top_level_word(head, "where") {
        Some(at) if head[at + "where".len()..].trim().is_empty() => (head[..at].trim(), true),
        Some(_) => return None,
        None => (head, false),
    };
    let mut out = format!("{keyword} {}", header(head)?);
    if has_where {
        out.push_str(" where");
    }
    for piece in pieces {
        out.push_str(" | ");
        out.push_str(&constructor(piece)?);
    }
    if let Some(deriving) = deriving {
        out.push(' ');
        out.push_str(&deriving_clause(deriving)?);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statement_keywords_are_unchanged() {
        let src = "theorem foo (n : ℕ) : n = n := sorry";
        assert_eq!(normalize_statement(src), normalize_lean4_to_oxilean(src));
    }

    #[test]
    fn implicit_binder_right_after_a_block_name_stays_a_binder() {
        // `{P}` after the name would be OxiLean's universe list; the empty
        // `.{}` keeps it an implicit binder, nothing is dropped.
        assert_eq!(
            normalize_statement(
                "structure IsIdeal {P} [LE P] (I : Set P) : Prop where (Nonempty : I.Nonempty)"
            ),
            "structure IsIdeal.{} {P} [LE P] (I : Set P) : Prop where (Nonempty : (I.Nonempty))"
        );
        assert_eq!(
            normalize_statement(
                "inductive FS {M} [AddSemigroup M] : M → Prop | head (m : M) : FS m"
            ),
            "inductive FS.{} {M} [AddSemigroup M] : M  ->  Prop | head (m : M) : FS m"
        );
        // Universes written by the source, a typed implicit binder and a
        // group of several names are left as they are.
        assert_eq!(
            normalize_statement("structure P.{u} {α : Type u} where (x : α)"),
            "structure P.{u} {α : Type u} where (x : α)"
        );
        assert_eq!(
            normalize_statement("structure P {α β} where (x : α)"),
            "structure P {α β} where (x : α)"
        );
    }

    #[test]
    fn abbrev_is_normalized_like_def() {
        assert_eq!(
            normalize_statement("abbrev Foo (n : ℕ) : Type := sorry"),
            "abbrev Foo : forall (n : Nat), Type := sorry"
        );
        assert_eq!(
            normalize_statement("abbrev N := sorry"),
            "abbrev N := sorry"
        );
    }

    #[test]
    fn abbrev_with_untyped_head_becomes_a_lambda() {
        // The binders of a head without a type are the parameters of the
        // value; they are kept as `fun` binders, not dropped.
        assert_eq!(
            normalize_statement("abbrev Writer ω := sorry"),
            "abbrev Writer := fun ω -> sorry"
        );
        assert_eq!(
            normalize_statement("abbrev Hom.hom {A B : AlgCat.{v} R} (f : Hom A B) := sorry"),
            "abbrev Hom_hom := fun {A B : AlgCat R} (f : Hom A B) -> sorry"
        );
    }

    #[test]
    fn declaration_without_body_gets_none() {
        assert_eq!(
            normalize_statement("opaque f : ℕ → ℕ"),
            "opaque f : Nat  ->  Nat"
        );
        assert_eq!(
            normalize_statement("opaque f : ℕ := sorry"),
            "opaque f : Nat := sorry"
        );
        assert_eq!(normalize_statement("axiom a : ℕ"), "axiom a : Nat");
    }

    #[test]
    fn body_as_written_in_the_source_is_replaced() {
        // Text that was not written by the extractor still has its body.
        assert_eq!(
            normalize_statement("theorem foo : 1 = 1 := by rfl"),
            "theorem foo : 1 = 1 := sorry"
        );
        assert_eq!(
            normalize_statement("opaque f : ℕ := 37"),
            "opaque f : Nat := sorry"
        );
    }

    #[test]
    fn example_has_no_name() {
        assert_eq!(
            normalize_statement("example (n : ℕ) : n = n := sorry"),
            "example : forall (n : Nat), n = n := sorry"
        );
        assert_eq!(
            normalize_statement("example : True := sorry"),
            "example : True := sorry"
        );
    }

    #[test]
    fn instance_name_and_priority_are_optional() {
        assert_eq!(
            normalize_statement("instance : Inhabited ℕ := sorry"),
            "instance : Inhabited Nat := sorry"
        );
        assert_eq!(
            normalize_statement("instance instFoo (n : ℕ) : Foo n := sorry"),
            "instance instFoo : forall (n : Nat), Foo n := sorry"
        );
        assert_eq!(
            normalize_statement("instance (priority := 100) foo : Bar a := sorry"),
            "instance (priority := 100) foo : Bar a := sorry"
        );
        assert_eq!(
            normalize_statement("instance (priority := low) (n : ℕ) : Bar n := sorry"),
            "instance (priority := low) : forall (n : Nat), Bar n := sorry"
        );
    }

    #[test]
    fn alias_names_are_normalized() {
        assert_eq!(normalize_statement("alias foo := bar"), "alias foo := bar");
        assert_eq!(
            normalize_statement("alias ⟨_, Foo.of_bar⟩ := foo_iff_bar"),
            "alias ⟨_, Foo_of_bar⟩ := foo_iff_bar"
        );
        assert_eq!(
            normalize_statement("alias _root_.LT.lt.eq_bot := eq_bot_of_lt"),
            "alias LT_lt_eq_bot := eq_bot_of_lt"
        );
    }

    #[test]
    fn structure_parts_are_normalized() {
        assert_eq!(
            normalize_statement("structure Point (α : Type*) where (x : α) (y : α)"),
            "structure Point (α : Type) where (x : α) (y : α)"
        );
        assert_eq!(
            normalize_statement(
                "structure S (n : ℕ) : Type extends P n, toQ : Q where mk :: (f (x : ℕ) : x = n := sorry) (g := sorry)"
            ),
            "structure S (n : Nat) : Type extends P n, toQ : Q where mk :: (f (x : Nat) : x = n := sorry) (g := sorry)"
        );
    }

    #[test]
    fn structure_modifiers_and_binder_kinds_are_kept() {
        assert_eq!(
            normalize_statement(
                "structure S where private mk :: (protected f : ℕ) {g : ℕ} [inst : Foo] ⦃h : ℕ⦄"
            ),
            "structure S where private mk :: (protected f : Nat) {g : Nat} [inst : Foo] {{h : Nat}}"
        );
        assert_eq!(
            normalize_statement("structure Foo.{u, v} (α : Type u) where (x : α)"),
            "structure Foo.{u, v} (α : Type u) where (x : α)"
        );
    }

    #[test]
    fn constructor_binders_are_kept() {
        assert_eq!(
            normalize_statement(
                "structure WithLp (p : ℝ≥0∞) (V : Type*) where toLp (p) :: (ofLp : V)"
            ),
            "structure WithLp (p : ENNReal) (V : Type) where toLp (p) :: (ofLp : V)"
        );
        // The `::` of a field's type does not name a constructor.
        assert_eq!(
            normalize_statement("structure S (a : ℕ) (l : List ℕ) where (h : a :: l = l)"),
            "structure S (a : Nat) (l : List Nat) where (h : a  Cons  l = l)"
        );
    }

    #[test]
    fn field_default_is_found_after_a_let_in_the_type() {
        // The `:=` of `letI I := X` is not the default of the field.
        assert_eq!(
            normalize_statement("class C (X : Type) where (f : letI I := X; I = I := sorry)"),
            "class C (X : Type) where (f : let I := X in I = I := sorry)"
        );
    }

    #[test]
    fn binder_default_value_is_sorry() {
        assert_eq!(
            normalize_statement(
                "structure S where (zero (i : ℕ) (hi : i + 2 ≤ n := by omega) : i = i)"
            ),
            "structure S where (zero (i : Nat) (hi : i + 2 ≤ n := sorry) : i = i)"
        );
    }

    #[test]
    fn structure_without_body() {
        assert_eq!(
            normalize_statement("class IsFoo (α : Type*) : Prop extends Bar α, Baz α"),
            "class IsFoo (α : Type) : Prop extends Bar α, Baz α"
        );
    }

    #[test]
    fn deriving_is_kept() {
        assert_eq!(
            normalize_statement("structure C where (depth : ℕ) deriving Repr, Lean.ToExpr"),
            "structure C where (depth : Nat) deriving Repr, Lean.ToExpr"
        );
    }

    #[test]
    fn inductive_parts_are_normalized() {
        assert_eq!(
            normalize_statement(
                "inductive Tree (α : Type u) : Type u | leaf : Tree α | node (l r : Tree α) (a : α) : Tree α"
            ),
            "inductive Tree (α : Type u) : Type u | leaf : Tree α | node (l r : Tree α) (a : α) : Tree α"
        );
        assert_eq!(
            normalize_statement("inductive Kind where | lin | part (n : ℕ) deriving Repr"),
            "inductive Kind where | lin | part (n : Nat) deriving Repr"
        );
        assert_eq!(
            normalize_statement("inductive Kind where | lin | protected part (n : ℕ)"),
            "inductive Kind where | lin | protected part (n : Nat)"
        );
    }

    #[test]
    fn class_forms() {
        assert_eq!(
            normalize_statement("class inductive IsNF : Prop | a : IsNF | b : IsNF"),
            "class inductive IsNF : Prop | a : IsNF | b : IsNF"
        );
        assert_eq!(
            normalize_statement("class abbrev Both (α : Type*) : Prop := Foo α, Bar α"),
            "class abbrev Both (α : Type) : Prop := Foo α, Bar α"
        );
    }

    #[test]
    fn unreadable_declaration_is_returned_as_extracted() {
        assert_eq!(normalize_statement("alias foo"), "alias foo");
    }
}
