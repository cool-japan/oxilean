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
use super::scan::{
    bracket_groups, first_word, split_top_level, starts_with_word, top_level_assign,
    top_level_colon, top_level_word,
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
        "abbrev" | "opaque" => statement(rest).map(|s| format!("{keyword} {s}")),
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

/// `name` and `binders` as the normalizer writes them: the name, and the
/// binders in the form the parser reads after `forall` (empty when there
/// are none).
fn name_and_binders(name: &str, binders: &str) -> Option<(String, String)> {
    let normalized = statement(&format!("{name} {binders} : {NO_TYPE} {BODY}"))?;
    let (name, rest) = normalized.split_once(':')?;
    let name = name.trim();
    if name.is_empty() || name.contains(char::is_whitespace) {
        return None;
    }
    let rest = without_body(rest)?.trim();
    if rest == NO_TYPE {
        return Some((name.to_string(), String::new()));
    }
    let binders = rest.strip_prefix("forall ")?.strip_suffix(NO_TYPE)?;
    let binders = binders.trim_end().strip_suffix(',')?.trim();
    Some((name.to_string(), binders.to_string()))
}

/// `name binders : ty`, normalized: the name and the type, with the binders
/// moved into the type as the statement normalizer does.
fn name_and_type(name: &str, binders: &str, ty: &str) -> Option<(String, String)> {
    let normalized = statement(&format!("{name} {binders} : {ty} {BODY}"))?;
    let (name, rest) = normalized.split_once(':')?;
    let name = name.trim();
    if name.is_empty() || name.contains(char::is_whitespace) {
        return None;
    }
    let ty = without_body(rest)?.trim();
    (!ty.is_empty()).then(|| (name.to_string(), ty.to_string()))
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
/// binders, and the result type if one is written.
fn header(text: &str) -> Option<String> {
    let (name, signature) = leading_name(text);
    let (binders, sort) = match top_level_colon(signature) {
        Some(colon) => (&signature[..colon], Some(signature[colon + 1..].trim())),
        None => (signature, None),
    };
    let (name, binders) = name_and_binders(name, binders.trim())?;
    let mut out = name;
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

/// The inside of one bracketed field: `names binders : type := sorry`.
fn field(inner: &str) -> Option<String> {
    let (signature, default) = match top_level_assign(inner) {
        Some(assign) => (inner[..assign].trim(), " := sorry"),
        None => (inner.trim(), ""),
    };
    let (lhs, ty) = match top_level_colon(signature) {
        Some(colon) => (
            signature[..colon].trim(),
            Some(signature[colon + 1..].trim()),
        ),
        None => (signature, None),
    };
    // The names come first; binders, if any, start at the first bracket.
    let binders_at = lhs.find(['(', '{', '[', '\u{2983}']).unwrap_or(lhs.len());
    let mut names = lhs[..binders_at].split_whitespace();
    let binders = lhs[binders_at..].trim();
    let first = names.next()?;
    let (first, ty) = match ty {
        Some(ty) => {
            let (name, ty) = name_and_type(first, binders, ty)?;
            (name, Some(ty))
        }
        // A field without a type overrides the default of an inherited
        // field; its binders belong to the value.
        None => (identifier(first)?, None),
    };
    let mut out = first;
    for name in names {
        out.push(' ');
        out.push_str(&identifier(name)?);
    }
    if let Some(ty) = ty {
        out.push_str(" : ");
        out.push_str(&ty);
    }
    out.push_str(default);
    Some(out)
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
        // The constructor name, `mk ::`, comes before the fields.
        if let Some(at) = fields.find("::") {
            let name = fields[..at].trim();
            if !name.is_empty() && !name.contains(|c: char| c.is_whitespace() || "([{".contains(c))
            {
                out.push_str(&format!(" {} ::", identifier(name)?));
                fields = fields[at + 2..].trim_start();
            }
        }
        for (open, inner, close) in bracket_groups(fields)? {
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

/// One constructor: `name`, `name binders` or `name binders : type`.
fn constructor(text: &str) -> Option<String> {
    let (lhs, ty) = match top_level_colon(text) {
        Some(colon) => (text[..colon].trim(), Some(text[colon + 1..].trim())),
        None => (text.trim(), None),
    };
    let (name, binders) = leading_name(lhs);
    // Binders may be bare names: `refl x : R x x`.
    match ty {
        Some(ty) => {
            let (name, ty) = name_and_type(name, binders, ty)?;
            Some(format!("{name} : {ty}"))
        }
        None => {
            let (name, binders) = name_and_binders(name, binders)?;
            if binders.is_empty() {
                Some(name)
            } else {
                Some(format!("{name} {binders}"))
            }
        }
    }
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
            "structure S (n : Nat) : Type extends P n, toQ : Q where mk :: (f : forall (x : Nat), x = n := sorry) (g := sorry)"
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
            "inductive Tree (α : Type u) : Type u | leaf : Tree α | node : forall (l r : Tree α) (a : α), Tree α"
        );
        assert_eq!(
            normalize_statement("inductive Kind where | lin | part (n : ℕ) deriving Repr"),
            "inductive Kind where | lin | part (n : Nat) deriving Repr"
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
