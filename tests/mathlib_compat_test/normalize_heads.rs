//! Normalization of every declaration kind.
//!
//! The parser reads Lean 4 declaration heads natively — names with dots,
//! `_root_` and `«…»`, universe parameters `.{u, v}`, every binder form
//! (`(x : A)`, `(x : A := v)`, `{x}`, `⦃x : A⦄`, `[C a]`, `[inst : C a]`,
//! bare names) — so the head of each declaration is kept as written and
//! only the terms in it go through the statement normalizer
//! ([`normalize_lean4_to_oxilean`], via [`type_expr`]), one by one:
//!
//! - `theorem`, `lemma`, `def`, `abbrev`, `axiom`, `opaque`, `example`,
//!   `instance`: the binders, the type and `:= sorry`;
//! - `structure`, `class`: the header, each parent and each field;
//! - `inductive`: the header and each constructor;
//! - `alias`: the names.
//!
//! Names (each component of a dotted name, each binder name) are normalized
//! like the names of a `def` ([`identifier`]), so a renamed identifier
//! (`𝕜`) is renamed the same way in the head and in the terms.
//!
//! The input is the one-line form written by the extractor
//! ([`super::extract`], [`super::extract_blocks`]).

use std::cell::RefCell;
use std::collections::HashMap;

use super::normalize::normalize_lean4_to_oxilean;
use super::normalize_2::find_top_level_assign;
use super::scan::{
    bracket_groups, first_word, is_ident_char, is_opener, split_top_level, starts_with_word,
    top_level_assign, top_level_colon, top_level_word,
};

/// Name given to a declaration that has none while it is normalized.
const ANONYMOUS: &str = "oxileanAnonymousDecl";

/// What the extractor and the normalizer put in place of a body.
const BODY: &str = ":= sorry";

/// Keywords of the parser written as words: a component of a dotted name
/// may be one of them (`Monic.def`, `Prop.forall`) and is kept as written,
/// as the parser reads it there.
const WORD_KEYWORDS: [&str; 45] = [
    "axiom",
    "def",
    "definition",
    "theorem",
    "lemma",
    "opaque",
    "inductive",
    "structure",
    "class",
    "instance",
    "namespace",
    "section",
    "variable",
    "variables",
    "parameter",
    "parameters",
    "constant",
    "constants",
    "end",
    "import",
    "export",
    "open",
    "attribute",
    "return",
    "Type",
    "Prop",
    "Sort",
    "fun",
    "forall",
    "let",
    "in",
    "if",
    "then",
    "else",
    "match",
    "with",
    "do",
    "have",
    "suffices",
    "show",
    "where",
    "from",
    "by",
    "exists",
    "example",
];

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
///
/// Every kind keeps its head as written — keyword, name (dots, `_root_`,
/// `«…»`, `.{u, v}`), each binder group with its bracket, names and default,
/// the instance priority and name — and only the terms in it (each binder
/// type, each default, the result type) go through the statement
/// normalizer, one by one.
pub(super) fn taken_apart(text: &str) -> Option<String> {
    taken_apart_glued(text).map(|t| separate_glued_arguments(&t))
}

/// Whether `c` can end an identifier (or a name with a suffix the
/// normalizer appends, such as `_plus`).
fn ends_name(c: char) -> bool {
    c.is_alphanumeric()
        || matches!(c, '_' | '\'' | '!' | '?')
        || ('\u{2080}'..='\u{209c}').contains(&c)
}

/// Put a space where the normalized text glues an application argument to
/// the term before it: `)x`, `](`, `}x`, `f(x)`, `A[M]`, `2_nth`, `1s`.
/// Lean's application needs
/// whitespace before each argument (`checkWsBefore`), and so does the parser
/// now; the normalizer's own rewrites (`‖x‖₊` → `(Norm x)_plus`, `.1` →
/// `_fst`, a notation's `C(` left as is) produced such glued text, which the
/// parser used to read as an application. The space keeps exactly that
/// reading. String literals are left alone.
fn separate_glued_arguments(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 16);
    let mut prev: Option<char> = None;
    // the number being read (digits after a character that is not part of a
    // name), so that `2_nth` is told apart from `x2_nth`
    let mut number = String::new();
    let mut in_string = false;
    let mut escaped = false;
    for c in text.chars() {
        if in_string {
            out.push(c);
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_string = false;
            }
            prev = Some(c);
            continue;
        }
        if let Some(p) = prev {
            let closes = matches!(p, ')' | ']' | '}');
            let glued = (closes && (c == '(' || c == '[' || c.is_alphanumeric() || c == '_'))
                || (ends_name(p) && (c == '(' || c == '['))
                || (!number.is_empty() && glued_to_number(&number, c));
            if glued {
                out.push(' ');
            }
            if c.is_ascii_digit() && (!number.is_empty() || !ends_name(p)) {
                number.push(c);
            } else {
                number.clear();
            }
        } else if c.is_ascii_digit() {
            number.push(c);
        }
        if c == '"' {
            in_string = true;
        }
        out.push(c);
        prev = Some(c);
    }
    out
}

/// Whether `c` right after the number literal `number` starts a name glued
/// to it (`2_nth`, `0_bang`, `1s`), and not a part of the literal itself
/// (`0x1F`, `0b10`, `1e5`).
fn glued_to_number(number: &str, c: char) -> bool {
    if !(c.is_alphabetic() || c == '_') {
        return false;
    }
    let radix_prefix = number == "0" && matches!(c, 'x' | 'X' | 'b' | 'B' | 'o' | 'O');
    !radix_prefix && !matches!(c, 'e' | 'E')
}

fn taken_apart_glued(text: &str) -> Option<String> {
    let (keyword, rest) = first_word(text);
    match keyword {
        "theorem" | "lemma" | "def" | "abbrev" | "axiom" | "opaque" => {
            let (name, signature) = leading_name(rest);
            let name = declaration_name(name)?;
            signature_declaration(&format!("{keyword} {name}"), keyword, signature)
        }
        "example" => signature_declaration("example", keyword, rest),
        "instance" => instance(rest),
        "alias" => alias(rest),
        "structure" => structure("structure", rest),
        "class" => class(rest),
        "inductive" => inductive("inductive", rest),
        _ => None,
    }
}

/// `head binders [: type] [:= value]`, where `head` is the keyword with the
/// name (already normalized) and `signature` the text after the name.
///
/// The value is written as `sorry` (the extractor already put `sorry` in
/// place of every body). Only an `axiom` and an `opaque` constant may come
/// without one; an `axiom` never has one. The body the extractor wrote ends
/// the text; a `:=` inside a tactic block of the type (`⟨x, by obtain ⟨z⟩
/// := h; …⟩`) is not the body's.
fn signature_declaration(head: &str, keyword: &str, signature: &str) -> Option<String> {
    let (signature, value) = match without_body(signature) {
        Some(signature) => (signature.trim(), Some("sorry")),
        None => match find_top_level_assign(signature) {
            Some(assign) => (
                signature[..assign].trim(),
                Some(signature[assign + 2..].trim()),
            ),
            None => (signature.trim(), None),
        },
    };
    let value_required = !matches!(keyword, "axiom" | "opaque");
    match (value.is_some(), keyword) {
        (true, "axiom") => return None,
        (false, _) if value_required => return None,
        _ => {}
    }
    let (binders, ty) = match top_level_colon(signature) {
        Some(colon) => (&signature[..colon], Some(signature[colon + 1..].trim())),
        None => (signature, None),
    };
    let type_required = !matches!(keyword, "def" | "abbrev" | "example");
    if type_required && ty.is_none() {
        return None;
    }
    let mut out = head.to_string();
    let binders = binder_list(binders)?;
    if !binders.is_empty() {
        out.push(' ');
        out.push_str(&binders);
    }
    if let Some(ty) = ty {
        out.push_str(" : ");
        out.push_str(&type_expr(ty)?);
    }
    if value.is_some() {
        out.push(' ');
        out.push_str(BODY);
    }
    Some(out)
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

thread_local! {
    /// [`identifier`] of each name seen by this scanner thread.
    static IDENTIFIERS: RefCell<HashMap<String, Option<String>>> = RefCell::new(HashMap::new());
    /// [`type_expr`] of each term seen by this scanner thread.
    static TYPES: RefCell<HashMap<String, Option<String>>> = RefCell::new(HashMap::new());
}

/// `compute(key)`, remembered in `cache`: the same binder types (`[Monoid
/// α]`, `(n : ℕ)`) come back in thousands of declarations.
fn memoized(
    cache: &'static std::thread::LocalKey<RefCell<HashMap<String, Option<String>>>>,
    key: &str,
    compute: impl FnOnce(&str) -> Option<String>,
) -> Option<String> {
    if let Some(hit) = cache.with(|c| c.borrow().get(key).cloned()) {
        return hit;
    }
    let value = compute(key);
    cache.with(|c| c.borrow_mut().insert(key.to_string(), value.clone()));
    value
}

/// The identifier `name` as the normalizer writes a declaration name (one
/// component of a dotted name, a binder name, a universe name).
fn identifier(name: &str) -> Option<String> {
    let name = name.trim();
    if name == "_" {
        return Some(name.to_string());
    }
    memoized(&IDENTIFIERS, name, |name| {
        let normalized = statement(&format!("{name} {BODY}"))?;
        let name = without_body(&normalized)?.trim();
        (!name.is_empty() && !name.contains(char::is_whitespace)).then(|| name.to_string())
    })
}

/// The term `ty` — a type, or a default value — as the normalizer writes
/// the type of a `def`.
fn type_expr(ty: &str) -> Option<String> {
    memoized(&TYPES, ty.trim(), |ty| {
        let normalized = statement(&format!("{ANONYMOUS} : {ty} {BODY}"))?;
        let rest = normalized.strip_prefix(ANONYMOUS)?.trim_start();
        let ty = without_body(rest.strip_prefix(':')?)?.trim();
        (!ty.is_empty()).then(|| ty.to_string())
    })
}

/// The name at the start of `text` and what follows it: identifier
/// characters, dots and `«…»` components, with `.{u, v}` after them.
fn leading_name(text: &str) -> (&str, &str) {
    let text = text.trim_start();
    let mut end = 0;
    while let Some(c) = text[end..].chars().next() {
        if c == '\u{AB}' {
            match text[end..].find('\u{BB}') {
                Some(close) => end += close + '\u{BB}'.len_utf8(),
                None => {
                    end = text.len();
                    break;
                }
            }
        } else if c == '.' && text[end + 1..].starts_with('{') {
            // `Foo.{u}` carries its universe parameters with the name.
            end = text[end..]
                .find('}')
                .map_or(text.len(), |close| end + close + 1);
            break;
        } else if is_ident_char(c) || c == '.' {
            end += c.len_utf8();
        } else {
            break;
        }
    }
    (&text[..end], text[end..].trim_start())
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
    let named = rest.starts_with(|c: char| c.is_alphabetic() || c == '_' || c == '\u{AB}');
    if named {
        let (name, signature) = leading_name(rest);
        head.push(' ');
        head.push_str(&declaration_name(name)?);
        rest = signature;
    }
    signature_declaration(&head, "instance", rest)
}

/// `alias new := old` and `alias ⟨forward, backward⟩ := old`; the names are
/// kept with their dots (see [`declaration_name`]).
fn alias(rest: &str) -> Option<String> {
    let assign = top_level_assign(rest)?;
    let (new, old) = (rest[..assign].trim(), rest[assign + 2..].trim());
    let old = declaration_name(old)?;
    match new.strip_prefix('\u{27E8}') {
        Some(inner) => {
            let inner = inner.strip_suffix('\u{27E9}')?;
            let names: Option<Vec<String>> = inner
                .split(',')
                .map(|name| declaration_name(name.trim()))
                .collect();
            Some(format!(
                "alias \u{27E8}{}\u{27E9} := {old}",
                names?.join(", ")
            ))
        }
        None => Some(format!("alias {} := {old}", declaration_name(new)?)),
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

/// A declaration name as written: its dots, a leading `_root_`, its
/// `«…»` components, and its universe parameters `.{u, v}`. Each other
/// component (and each universe) is normalized like a name on its own; a
/// keyword written as a word is kept in a dotted name, as the parser reads
/// it there.
fn declaration_name(name: &str) -> Option<String> {
    let name = name.trim();
    let (base, universes) = match name.strip_suffix('}').and_then(|n| n.rsplit_once(".{")) {
        Some((base, universes)) => (base, Some(universes)),
        None => (name, None),
    };
    // White space only inside a `«…»` component.
    let unquoted = name_components(base)
        .into_iter()
        .filter(|part| !part.starts_with('\u{AB}'))
        .any(|part| part.contains(char::is_whitespace));
    if base.is_empty() || unquoted {
        return None;
    }
    let components = name_components(base);
    let dotted = components.len() > 1;
    let components: Option<Vec<String>> = components
        .into_iter()
        .map(|part| {
            if part == "_root_"
                || part.starts_with('\u{AB}')
                || (dotted && WORD_KEYWORDS.contains(&part))
            {
                Some(part.to_string())
            } else if part.is_empty() {
                None
            } else if plain_identifier(part) && (dotted || !WORD_KEYWORDS.contains(&part)) {
                // Read by the lexer as it is; the statement normalizer would
                // take a name like `Iff` for the proposition `Iff _`.
                Some(part.to_string())
            } else {
                identifier(part)
            }
        })
        .collect();
    let mut out = components?.join(".");
    if let Some(universes) = universes {
        let universes: Option<Vec<String>> =
            universes.split(',').map(|u| identifier(u.trim())).collect();
        out.push_str(&format!(".{{{}}}", universes?.join(", ")));
    }
    Some(out)
}

/// Whether `part` is an ASCII identifier (`[A-Za-z_][A-Za-z0-9_']*`), which
/// the lexer reads as it is.
fn plain_identifier(part: &str) -> bool {
    let mut chars = part.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '\'')
}

/// The components of a dotted name: split at the dots outside `«…»`.
fn name_components(name: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut quoted = false;
    let mut start = 0;
    for (i, c) in name.char_indices() {
        match c {
            '\u{AB}' => quoted = true,
            '\u{BB}' => quoted = false,
            '.' if !quoted => {
                parts.push(&name[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(&name[start..]);
    parts
}

/// A list of binders — bracket groups and bare names — each kept with its
/// bracket, names and default, its terms normalized one by one: `(a b : A)`,
/// `(n : A := v)`, `{a : A}`, `{i j}`, `⦃a : A⦄`, `{{a : A}}`, `[C a]`,
/// `[inst : C a]`, `x`, `_`.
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
        for (open, inner, close) in bracket_groups(piece)? {
            out.push(binder_group(open, inner, close)?);
        }
    }
    Some(out.join(" "))
}

/// One bracketed binder group.
fn binder_group(open: char, inner: &str, close: char) -> Option<String> {
    let (open, close, inner) = match (open, close) {
        // `{{a : A}}`: the strict-implicit group in its other spelling.
        ('{', '}') if inner.starts_with('{') && inner.ends_with('}') => {
            let groups = bracket_groups(inner)?;
            let [('{', inside, '}')] = groups.as_slice() else {
                return None;
            };
            ("{{", "}}", *inside)
        }
        ('(', ')') => ("(", ")", inner),
        ('{', '}') => ("{", "}", inner),
        ('[', ']') => ("[", "]", inner),
        ('\u{2983}', '\u{2984}') => ("\u{2983}", "\u{2984}", inner),
        _ => return None,
    };
    // An instance group names at most one binder (`[inst : C a]`); a
    // colon after anything else belongs to the class term
    // (`[DecidablePred fun x : β ↦ p x]`).
    let named = top_level_colon(inner).filter(|&colon| {
        let names = &inner[..colon];
        is_name_list(names) && (open != "[" || names.split_whitespace().count() == 1)
    });
    let inside = match named {
        // `names : type`, with a default value in an explicit group.
        Some(colon) => {
            let names = names(&inner[..colon])?;
            let rest = &inner[colon + 1..];
            match find_top_level_assign(rest) {
                Some(assign) if open == "(" => format!(
                    "{names} : {} := {}",
                    type_expr(rest[..assign].trim())?,
                    default_value(rest[assign + 2..].trim())?
                ),
                Some(_) => return None,
                None => format!("{names} : {}", type_expr(rest.trim())?),
            }
        }
        // `[C a]`: an anonymous instance binder.
        None if open == "[" => type_expr(inner)?,
        // `{i j}`, `(x)`: names without a type.
        None if is_name_list(inner) => names(inner)?,
        // `(h := v)`, `(a b := v)`: names with a default and no type.
        None if open == "(" => {
            let assign = find_top_level_assign(inner)?;
            let names_text = &inner[..assign];
            if !is_name_list(names_text) {
                return None;
            }
            format!(
                "{} := {}",
                names(names_text)?,
                default_value(inner[assign + 2..].trim())?
            )
        }
        None => return None,
    };
    Some(format!("{open}{inside}{close}"))
}

/// A default value: a tactic block (`by omega`) is `sorry`, like every
/// other proof the extractor replaces; a term is kept and normalized.
fn default_value(value: &str) -> Option<String> {
    if value.is_empty() {
        None
    } else if starts_with_word(value, "by") {
        Some("sorry".to_string())
    } else {
        type_expr(value)
    }
}

/// Whether `text` is one or more white-space separated names. A keyword
/// written as a word (`fun`, `by`, `let`, …) is not a name, as the parser
/// takes only identifiers and `_` there: `DecidablePred fun x` before a
/// colon is the start of a term, not three binder names.
fn is_name_list(text: &str) -> bool {
    let mut words = text.split_whitespace().peekable();
    words.peek().is_some()
        && words.all(|w| {
            !WORD_KEYWORDS.contains(&w)
                && w.chars()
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
    fn statement_head_is_kept_and_its_terms_normalized() {
        assert_eq!(
            normalize_statement("theorem foo (n : ℕ) : n = n := sorry"),
            "theorem foo (n : Nat) : n = n := sorry"
        );
        assert_eq!(
            normalize_statement(
                "theorem semiconj [Add G] [Add H] [AddConstMapClass F G H a b] (f : F) : Semiconj f (· + a) (· + b) := sorry"
            ),
            "theorem semiconj [Add G] [Add H] [AddConstMapClass F G H a b] (f : F) : Semiconj f (fun x -> x + a) (fun x -> x + b) := sorry"
        );
        assert_eq!(
            normalize_statement("lemma foo.{u} {α : Type u} ⦃x : α⦄ {n} m : x = x := sorry"),
            "lemma foo.{u} {α : Type u} ⦃x : α⦄ {n} m : x = x := sorry"
        );
    }

    #[test]
    fn names_keep_their_dots_root_quotes_and_keywords() {
        assert_eq!(
            normalize_statement("theorem _root_.Foo.bar.baz : True := sorry"),
            "theorem _root_.Foo.bar.baz : True := sorry"
        );
        assert_eq!(
            normalize_statement("theorem Monic.def (p : ℕ) : True := sorry"),
            "theorem Monic.def (p : Nat) : True := sorry"
        );
        assert_eq!(
            normalize_statement("theorem Foo.«exists» : True := sorry"),
            "theorem Foo.«exists» : True := sorry"
        );
    }

    #[test]
    fn binder_default_term_is_kept() {
        assert_eq!(
            normalize_statement("def f (n : ℕ := 5) (h : 0 < n := by omega) : ℕ := sorry"),
            "def f (n : Nat := 5) (h : 0 < n := sorry) : Nat := sorry"
        );
    }

    #[test]
    fn abbrev_is_normalized_like_def() {
        assert_eq!(
            normalize_statement("abbrev Foo (n : ℕ) : Type := sorry"),
            "abbrev Foo (n : Nat) : Type := sorry"
        );
        assert_eq!(
            normalize_statement("abbrev N := sorry"),
            "abbrev N := sorry"
        );
    }

    #[test]
    fn head_without_type_keeps_its_binders() {
        assert_eq!(
            normalize_statement("abbrev Writer ω := sorry"),
            "abbrev Writer ω := sorry"
        );
        assert_eq!(
            normalize_statement("abbrev Hom.hom {A B : AlgCat.{v} R} (f : Hom A B) := sorry"),
            "abbrev Hom.hom {A B : AlgCat R} (f : Hom A B) := sorry"
        );
        assert_eq!(
            normalize_statement("def GradedMonoid [Monoid ι] (A : ι → Type*) := sorry"),
            "def GradedMonoid [Monoid ι] (A : ι  ->  Type) := sorry"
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
            "example (n : Nat) : n = n := sorry"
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
            "instance instFoo (n : Nat) : Foo n := sorry"
        );
        assert_eq!(
            normalize_statement("instance (priority := 100) foo : Bar a := sorry"),
            "instance (priority := 100) foo : Bar a := sorry"
        );
        assert_eq!(
            normalize_statement("instance (priority := low) (n : ℕ) : Bar n := sorry"),
            "instance (priority := low) (n : Nat) : Bar n := sorry"
        );
        assert_eq!(
            normalize_statement("instance Foo.instBar.{u} [Monoid α] : Bar α := sorry"),
            "instance Foo.instBar.{u} [Monoid α] : Bar α := sorry"
        );
    }

    #[test]
    fn alias_names_are_normalized() {
        assert_eq!(normalize_statement("alias foo := bar"), "alias foo := bar");
        assert_eq!(
            normalize_statement("alias ⟨_, Foo.of_bar⟩ := foo_iff_bar"),
            "alias ⟨_, Foo.of_bar⟩ := foo_iff_bar"
        );
        assert_eq!(
            normalize_statement("alias _root_.LT.lt.eq_bot := eq_bot_of_lt"),
            "alias _root_.LT.lt.eq_bot := eq_bot_of_lt"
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
            "structure S where private mk :: (protected f : Nat) {g : Nat} [inst : Foo] ⦃h : Nat⦄"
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
