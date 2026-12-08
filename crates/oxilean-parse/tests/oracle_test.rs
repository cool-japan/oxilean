//! Oracle tests (D9): OxiLean's term parser against real Lean.
//!
//! `tests/oracle/cases.txt` lists the cases in groups. A group is a sequence
//! of preamble commands (lines starting with `> `: notation commands,
//! `namespace` / `section` / `end`, `open`, `set_option`) and term texts;
//! each term is parsed in the environment the commands before it in the
//! group describe. `tests/oracle/expected.tsv` holds Lean's own syntax tree
//! of every case (or Lean's error), written by the ignored test
//! [`regenerate_oracle_data`], which runs the Lean binary named by the
//! environment variable `OXILEAN_LEAN_BIN` on files made of
//! `tests/oracle/canon.lean` and the group's commands. Lean is needed only to
//! regenerate the data, not to run [`oxilean_matches_lean`].
//!
//! The comparison renders both trees in one canonical form (see
//! [`norm_lean`] and [`render_oxi`]):
//! * identifiers by name (a projection chain `x.f.g` of OxiLean's lexer is
//!   one dotted name, as it is one identifier for Lean), literals by text;
//! * application flattened: `(app f a b)`;
//! * parentheses dropped (Lean keeps a `paren` node, OxiLean does not);
//! * every notation node, and the arrow, as its atoms and children in
//!   source order without the node kind: `(a + (b * c))`, `(- x)`,
//!   `(A → B)`; ASCII spellings of atoms map to the main spelling
//!   (`<=` → `≤`, `->` → `→`, `/\` → `∧`, …);
//! * the builtin forms whose node shape differs by design get a fixed
//!   rendering: `(ann e T)`, `(tuple a b)`, `(⟨⟩ a b)`, `(named x e)`,
//!   `(list a b)`, `(proj e f)`, `(Type u)`, `(fun x y body)`; a bare
//!   `Sort` (OxiLean's tree: `Sort 0` = `Prop`) renders as `Sort`.
//!
//! A case whose Lean result is an error must be an error for OxiLean too;
//! the messages are not compared. Cases where OxiLean deliberately differs
//! are listed in [`DELIBERATE`] with the reason.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::PathBuf;

use oxilean_parse::ast_impl::NotationApp;
use oxilean_parse::notation_system::NotationItem;
use oxilean_parse::{
    Binder, BinderKind, Lexer, Literal, Located, Parser, SortKind, SurfaceExpr, SyntaxEnv,
    TokenKind,
};

// Reasons shared by the deliberate differences of the W6a review groups
// (`rv-…`: the inputs where the W6a gatekeeper found OxiLean and Lean to
// differ; most are older gaps of the term grammar, stage 2).
const R_BIGNAT: &str = "Lean's literals are unbounded; OxiLean's are 64-bit and a larger one is now a lexer error instead of a wrong value (stage 2, D8)";
const R_BINDER: &str = "Lean's dependent-arrow binders, `x : α` / `x ∈ s` binder forms and pattern `fun`: pre-existing, stage 2 (D8; W6a review major 8)";
const R_CHOICE: &str = "two parses tie with equal priority: Lean builds a `choice` node, OxiLean keeps the earlier registration and counts the ambiguity";
const R_CORE: &str = "core term syntax OxiLean's core environment does not have yet (`<$>`, `<*>`, `<|>`, `>>`, `<|`, `|>`, `$`, `↑`): pre-existing, stage 2 (D8; W6a review major 8)";
const R_DOT: &str = "Lean's `dotIdent` / trailing `.` forms and `x .f` application: pre-existing, stage 2 (D8; W6a review major 8)";
const R_FUNTOK: &str = "Lean's `fun` binder is a term, so a declared token there is the notation; OxiLean's binder is a name and rejects a token (W6a fix of the review blocker)";
const R_INDEX: &str = "Lean's `f[x]` index and `?x` synthetic-hole forms: pre-existing, stage 2 (D8; W6a review major 8)";
const R_LEAN3: &str = "Lean 3 keywords and OxiLean-only syntax (`f!`, `at`, `constant`, `parameter`, `definition`, `variables`, `lemma`) that OxiLean still treats specially: pre-existing, stage 2 (D8; W6a review minor)";
const R_PIPE: &str = "Lean's `|>.` pipeline projection: pre-existing, stage 2 (D8)";
const R_SORT: &str = "Lean's universe-level argument of `Type` / `Sort` (OxiLean reads it as an application): pre-existing, stage 2 (D8; W6a review major 8)";
const R_UNIV: &str =
    "Lean's `explicitUniv` term form (`.{` token) and `@f`: pre-existing, stage 2 (D8)";

/// Cases where OxiLean deliberately differs from Lean: (group, term, reason).
const DELIBERATE: &[(&str, &str, &str)] = &[
    (
        "after-dot",
        ".inl",
        "Lean's `dotIdent` term form; OxiLean does not have it yet (stage 2, D8)",
    ),
    (
        "after-dot",
        "f.{u}",
        "Lean's `explicitUniv` term form (`.{` token); OxiLean does not have it yet (stage 2, D8)",
    ),
    (
        "overload",
        "a \u{22b9} b",
        "two notations parse equally far with equal priority: Lean builds a `choice` node, \
     OxiLean keeps the earlier registration and counts the ambiguity",
    ),
    ("rv-g-other-core", "a <$> b <*> c", R_CORE),
    ("rv-g-other-core", "a <*> b <$> c", R_CORE),
    ("rv-g-other-core", "a <|> b", R_CORE),
    ("rv-g-other-core", "a >> b", R_CORE),
    ("rv-g-other-core", "a *> b <* c", R_CORE),
    ("rv-g-other-core", "{}", R_CHOICE),
    ("rv-g-other-core", "a <| b", R_CORE),
    ("rv-g-other-core", "a |> b", R_CORE),
    ("rv-g-other-core", "a $ b", R_CORE),
    ("rv-g-other-core", "↑a", R_CORE),
    ("rv-g-app", "x . f", R_DOT),
    ("rv-g-app", "x .f", R_DOT),
    ("rv-g-app", "x. f", R_DOT),
    ("rv-g-app", "(x). f", R_DOT),
    ("rv-g-app", "(x) .f", R_DOT),
    ("rv-g-app", "f[x]", R_INDEX),
    ("rv-g-app", "f ?x", R_INDEX),
    ("rv-g-app", "?x", R_INDEX),
    ("rv-g-arrow-binder", "(x : α) → β x", R_BINDER),
    ("rv-g-arrow-binder", "(x y : α) → β", R_BINDER),
    ("rv-g-arrow-binder", "{x : α} → β x", R_BINDER),
    ("rv-g-arrow-binder", "[C α] → β", R_BINDER),
    ("rv-g-arrow-binder", "∀ x : α, p x", R_BINDER),
    ("rv-g-arrow-binder", "∀ x ∈ s, p x", R_BINDER),
    ("rv-g-arrow-binder", "∃ x ∈ s, p x", R_BINDER),
    ("rv-g-arrow-binder", "fun x : α => x", R_BINDER),
    ("rv-g-arrow-binder", "fun ⟨a, b⟩ => a", R_BINDER),
    ("rv-g-sorts", "Type (u+1)", R_SORT),
    ("rv-g-sorts", "Type (u + 1)", R_SORT),
    ("rv-g-sorts", "Type _", R_SORT),
    ("rv-g-sorts", "Sort (max u v)", R_SORT),
    ("rv-g-sorts", "Sort (imax u v)", R_SORT),
    ("rv-g-sorts", "Type (max u v + 1)", R_SORT),
    ("rv-g-sorts", "Type max u v", R_SORT),
    ("rv-g-sorts", "Sort max u v", R_SORT),
    ("rv-g-sorts", "(α : Type u) → α → α", R_SORT),
    ("rv-g-sorts", "Type 0", R_SORT),
    ("rv-g-sorts", "Sort 0", R_SORT),
    ("rv-g-sorts", "Type (0)", R_SORT),
    ("rv-g-notation-mixfix", "a ^^ b ^^ c", R_CHOICE),
    ("rv-g-notation-mixfix", "fun π => π", R_FUNTOK),
    ("rv-g-overload", "a ⊹ b", R_CHOICE),
    ("rv-g-overload", "a ⊹ b ⊹ c ⊹ d", R_CHOICE),
    ("rv-g-overload-prec", "a + b", R_CHOICE),
    ("rv-g-overload-prec", "a + b * c", R_CHOICE),
    ("rv-g-ident-token", "fun e => e", R_FUNTOK),
    ("rv-g-ident-token", "x .y", R_DOT),
    ("rv-g-phi", "φa[x]", R_INDEX),
    ("rv-g-numbers", "2 .succ", R_DOT),
    ("rv-g-numbers", "18446744073709551616", R_BIGNAT),
    ("rv-g-idents", "f! x", R_LEAN3),
    ("rv-g-idents", "a.b.", R_DOT),
    ("rv-g-idents", "a.", R_DOT),
    ("rv-g-idents", ".a", R_DOT),
    ("rv-g-idents", "f at x", R_LEAN3),
    ("rv-g-idents", "f constant", R_LEAN3),
    ("rv-g-idents", "f parameter", R_LEAN3),
    ("rv-g-idents", "definition", R_LEAN3),
    ("rv-g-idents", "variables", R_LEAN3),
    ("rv-g-idents", "lemma", R_LEAN3),
    ("rv-g-idents", "f.{u}", R_UNIV),
    ("rv-g-idents", "@f x", R_UNIV),
    ("rv-h-misc-terms", "x |>.f", R_PIPE),
    ("fix-dotted-token", "fun π => π", R_FUNTOK),
];

fn oracle_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("oracle")
}

// ---------------------------------------------------------------------------
// The case file
// ---------------------------------------------------------------------------

/// One line of a group.
#[derive(Clone, Debug)]
enum Line {
    /// A preamble command.
    Command(String),
    /// A term to parse, with its index in the group.
    Term(usize, String),
}

/// A group of cases.
#[derive(Clone, Debug)]
struct Group {
    name: String,
    lines: Vec<Line>,
}

fn read_cases() -> Vec<Group> {
    let path = oracle_dir().join("cases.txt");
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) => panic!("cannot read {}: {e}", path.display()),
    };
    let mut groups: Vec<Group> = Vec::new();
    for raw in text.lines() {
        if raw.trim().is_empty() || raw.starts_with('#') {
            continue;
        }
        if let Some(name) = raw.strip_prefix("== ") {
            groups.push(Group {
                name: name.trim().to_string(),
                lines: Vec::new(),
            });
            continue;
        }
        let Some(group) = groups.last_mut() else {
            panic!("case outside a group: {raw}");
        };
        if let Some(cmd) = raw.strip_prefix("> ") {
            group.lines.push(Line::Command(cmd.to_string()));
        } else {
            let index = group
                .lines
                .iter()
                .filter(|l| matches!(l, Line::Term(..)))
                .count();
            group.lines.push(Line::Term(index, raw.to_string()));
        }
    }
    groups
}

/// Lean's result for each (group, index): (term, tree or `ERROR …`).
fn read_expected() -> HashMap<(String, usize), (String, String)> {
    let path = oracle_dir().join("expected.tsv");
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) => panic!("cannot read {}: {e}", path.display()),
    };
    let mut out = HashMap::new();
    for line in text.lines() {
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        let cols: Vec<&str> = line.splitn(4, '\t').collect();
        let [group, index, term, tree] = cols.as_slice() else {
            panic!("malformed line in expected.tsv: {line}");
        };
        let Ok(index) = index.parse::<usize>() else {
            panic!("malformed index in expected.tsv: {line}");
        };
        out.insert(
            (group.to_string(), index),
            (term.to_string(), tree.to_string()),
        );
    }
    out
}

// ---------------------------------------------------------------------------
// Lean's trees
// ---------------------------------------------------------------------------

/// A tree as Lean's canonical form prints it.
#[derive(Clone, Debug, PartialEq)]
enum Tree {
    Atom(String),
    Ident(String),
    Node(String, Vec<Tree>),
    Null(Vec<Tree>),
    Missing,
}

struct TreeReader<'a> {
    chars: Vec<char>,
    pos: usize,
    src: &'a str,
}

impl<'a> TreeReader<'a> {
    fn new(src: &'a str) -> Self {
        TreeReader {
            chars: src.chars().collect(),
            pos: 0,
            src,
        }
    }
    fn skip_ws(&mut self) {
        while self.chars.get(self.pos).is_some_and(|c| *c == ' ') {
            self.pos += 1;
        }
    }
    fn fail(&self, what: &str) -> String {
        format!("{what} at {} in `{}`", self.pos, self.src)
    }
    fn tree(&mut self) -> Result<Tree, String> {
        self.skip_ws();
        match self.chars.get(self.pos).copied() {
            Some('(') => {
                self.pos += 1;
                let kind = self.bare()?;
                let children = self.children(')')?;
                Ok(Tree::Node(kind, children))
            }
            Some('[') => {
                self.pos += 1;
                Ok(Tree::Null(self.children(']')?))
            }
            Some('"') => Ok(Tree::Atom(self.string()?)),
            Some('<') if self.src[self.byte_pos()..].starts_with("<missing>") => {
                self.pos += "<missing>".len();
                Ok(Tree::Missing)
            }
            Some(_) => Ok(Tree::Ident(self.bare()?)),
            None => Err(self.fail("unexpected end")),
        }
    }
    fn byte_pos(&self) -> usize {
        self.chars[..self.pos].iter().map(|c| c.len_utf8()).sum()
    }
    fn children(&mut self, close: char) -> Result<Vec<Tree>, String> {
        let mut out = Vec::new();
        loop {
            self.skip_ws();
            match self.chars.get(self.pos).copied() {
                Some(c) if c == close => {
                    self.pos += 1;
                    return Ok(out);
                }
                Some(_) => out.push(self.tree()?),
                None => return Err(self.fail("unclosed node")),
            }
        }
    }
    /// A name: up to a space or bracket, `«…»` kept whole.
    fn bare(&mut self) -> Result<String, String> {
        let mut out = String::new();
        let mut quoted = false;
        while let Some(&c) = self.chars.get(self.pos) {
            if !quoted && (c == ' ' || c == '(' || c == ')' || c == '[' || c == ']') {
                break;
            }
            if c == '\u{ab}' {
                quoted = true;
            } else if c == '\u{bb}' {
                quoted = false;
            }
            out.push(c);
            self.pos += 1;
        }
        if out.is_empty() {
            Err(self.fail("expected a name"))
        } else {
            Ok(out)
        }
    }
    /// A Lean string literal (as `String.quote` writes it), decoded.
    fn string(&mut self) -> Result<String, String> {
        self.pos += 1;
        let mut out = String::new();
        loop {
            let Some(&c) = self.chars.get(self.pos) else {
                return Err(self.fail("unterminated atom"));
            };
            self.pos += 1;
            match c {
                '"' => return Ok(out),
                '\\' => {
                    let Some(&e) = self.chars.get(self.pos) else {
                        return Err(self.fail("unterminated escape"));
                    };
                    self.pos += 1;
                    match e {
                        'n' => out.push('\n'),
                        't' => out.push('\t'),
                        'x' | 'u' => {
                            let digits = if e == 'x' { 2 } else { 4 };
                            let hex: String =
                                self.chars[self.pos..self.pos + digits].iter().collect();
                            self.pos += digits;
                            let code = u32::from_str_radix(&hex, 16)
                                .map_err(|_| self.fail("bad escape"))?;
                            out.push(char::from_u32(code).ok_or_else(|| self.fail("bad char"))?);
                        }
                        other => out.push(other),
                    }
                }
                other => out.push(other),
            }
        }
    }
}

fn parse_tree(src: &str) -> Result<Tree, String> {
    let mut reader = TreeReader::new(src);
    let tree = reader.tree()?;
    reader.skip_ws();
    if reader.pos != reader.chars.len() {
        return Err(reader.fail("trailing text"));
    }
    Ok(tree)
}

/// The main spelling of an atom written in an ASCII alternative.
fn norm_atom(atom: &str) -> String {
    match atom {
        "->" => "\u{2192}",
        "<=" => "\u{2264}",
        ">=" => "\u{2265}",
        "/\\" => "\u{2227}",
        "\\/" => "\u{2228}",
        "<->" => "\u{2194}",
        "\u{3bb}" => "fun",
        other => other,
    }
    .to_string()
}

/// The term children of a node: null nodes flattened, atoms dropped.
fn term_children(children: &[Tree]) -> Vec<&Tree> {
    let mut out = Vec::new();
    for child in children {
        match child {
            Tree::Null(inner) => out.extend(term_children(inner)),
            Tree::Atom(_) => {}
            Tree::Node(kind, _) if kind == "Lean.Parser.Term.hygienicLParen" => {}
            other => out.push(other),
        }
    }
    out
}

/// The application head and arguments of an `app` node, flattened through
/// parenthesised applications in head position (OxiLean keeps no
/// parentheses, so `(f a) b` and `f a b` are the same tree there).
fn app_parts(tree: &Tree) -> Option<(&Tree, Vec<&Tree>)> {
    let Tree::Node(kind, children) = tree else {
        return None;
    };
    if kind != "Lean.Parser.Term.app" {
        return None;
    }
    let head = strip_paren(children.first()?);
    let args = term_children(&children[1..]);
    match app_parts(head) {
        Some((inner_head, mut inner_args)) => {
            inner_args.extend(args);
            Some((inner_head, inner_args))
        }
        None => Some((head, args)),
    }
}

fn strip_paren(tree: &Tree) -> &Tree {
    match tree {
        Tree::Node(kind, children) if kind == "Lean.Parser.Term.paren" => {
            match term_children(children).first() {
                Some(inner) => strip_paren(inner),
                None => tree,
            }
        }
        _ => tree,
    }
}

/// Lean's tree in the comparison form.
fn norm_lean(tree: &Tree) -> String {
    match tree {
        Tree::Atom(a) => norm_atom(a),
        Tree::Ident(name) => name.clone(),
        Tree::Missing => "<missing>".to_string(),
        Tree::Null(children) => children.iter().map(norm_lean).collect::<Vec<_>>().join(" "),
        Tree::Node(kind, children) => norm_lean_node(kind, children, tree),
    }
}

fn join_norm(parts: &[&Tree]) -> String {
    parts
        .iter()
        .map(|t| norm_lean(t))
        .collect::<Vec<_>>()
        .join(" ")
}

fn norm_lean_node(kind: &str, children: &[Tree], whole: &Tree) -> String {
    let terms = term_children(children);
    match kind {
        "num" | "str" | "scientific" | "char" | "fieldIdx" => match children.first() {
            Some(Tree::Atom(text)) => text.clone(),
            _ => format!("({kind}?)"),
        },
        "Lean.Parser.Term.paren" => match terms.first() {
            Some(inner) => norm_lean(inner),
            None => "(paren?)".to_string(),
        },
        "Lean.Parser.Term.app" => match app_parts(whole) {
            Some((head, args)) => format!("(app {} {})", norm_lean(head), join_norm(&args)),
            None => "(app?)".to_string(),
        },
        "Lean.Parser.Term.hole" => "_".to_string(),
        "Lean.Parser.Term.type" => match terms.first() {
            Some(level) => format!("(Type {})", norm_lean(level)),
            None => "Type".to_string(),
        },
        "Lean.Parser.Term.sort" => match terms.first() {
            Some(level) => format!("(Sort {})", norm_lean(level)),
            None => "Sort".to_string(),
        },
        "Lean.Parser.Term.prop" => "Prop".to_string(),
        "Lean.Parser.Term.typeAscription" => {
            let parts: Vec<&Tree> = terms
                .into_iter()
                .filter(
                    |t| !matches!(t, Tree::Node(k, _) if k == "Lean.Parser.Term.hygienicLParen"),
                )
                .collect();
            format!("(ann {})", join_norm(&parts))
        }
        "Lean.Parser.Term.tuple" => {
            let parts: Vec<&Tree> = terms
                .into_iter()
                .filter(
                    |t| !matches!(t, Tree::Node(k, _) if k == "Lean.Parser.Term.hygienicLParen"),
                )
                .collect();
            format!("(tuple {})", join_norm(&parts))
        }
        "Lean.Parser.Term.anonymousCtor" => format!("(\u{27e8}\u{27e9} {})", join_norm(&terms)),
        "Lean.Parser.Term.namedArgument" => format!("(named {})", join_norm(&terms)),
        "\u{ab}term[_]\u{bb}" => format!("(list {})", join_norm(&terms)),
        "Lean.Parser.Term.proj" => match terms.as_slice() {
            // `(e).y.z`: Lean's field is the dotted name `y.z`; OxiLean keeps
            // a chain of projections.
            [inner, Tree::Ident(field)] => {
                let mut out = norm_lean(inner);
                for part in field.split('.') {
                    out = format!("(proj {out} {part})");
                }
                out
            }
            _ => format!("(proj {})", join_norm(&terms)),
        },
        "Lean.Parser.Term.forall" => format!("(\u{2200} {})", join_norm(&terms)),
        "Lean.Parser.Term.fun" => match terms.first() {
            Some(Tree::Node(k, inner)) if k == "Lean.Parser.Term.basicFun" => {
                let parts = term_children(inner);
                format!("(fun {})", join_norm(&parts))
            }
            _ => "(fun?)".to_string(),
        },
        _ => {
            // A notation node (or another node whose atoms and children in
            // source order are its rendering).
            let mut parts = Vec::new();
            flatten_items(children, &mut parts);
            format!("({})", parts.join(" "))
        }
    }
}

fn flatten_items(children: &[Tree], out: &mut Vec<String>) {
    for child in children {
        match child {
            Tree::Null(inner) => flatten_items(inner, out),
            other => out.push(norm_lean(other)),
        }
    }
}

// ---------------------------------------------------------------------------
// OxiLean's trees
// ---------------------------------------------------------------------------

/// The operators whose tree keeps the shape OxiLean's parser gave them
/// before notations were table-driven (`App(App(Var(head), a), b)`), and
/// the prefix ones (`App(Var(head), a)`).
const LEGACY_BINARY: &[&str] = &[
    "+", "-", "*", "/", "%", "^", "&&", "||", "And", "Or", "Iff", "Eq", "Ne", "Lt", "Le", "Gt",
    "Ge",
];
const LEGACY_UNARY: &[&str] = &["Not", "Neg"];

/// The source text of a span (char offsets).
fn source_text(src: &[char], span: &oxilean_parse::Span) -> String {
    src.get(span.start..span.end)
        .map(|s| s.iter().collect())
        .unwrap_or_default()
}

/// Whether a legacy head was written as an operator (its source text is not
/// the head name written as an identifier).
fn written_as_operator(src: &[char], head: &Located<SurfaceExpr>, name: &str) -> Option<String> {
    let text = source_text(src, &head.span);
    if text == name && name.chars().all(|c| c.is_alphanumeric() || c == '_') {
        None
    } else {
        Some(norm_atom(&text))
    }
}

/// A projection chain of plain names (`x.f.g`) as its parts.
fn dotted_parts(e: &SurfaceExpr) -> Option<Vec<String>> {
    match e {
        SurfaceExpr::Var(name) => Some(vec![name.clone()]),
        SurfaceExpr::Proj(inner, field) if !field.chars().all(|c| c.is_ascii_digit()) => {
            let mut parts = dotted_parts(&inner.value)?;
            parts.push(field.clone());
            Some(parts)
        }
        _ => None,
    }
}

/// A name part as Lean prints it: in guillemets unless it is an identifier
/// part (`«f g»`, `«a.b»`, `«»`).
fn print_part(part: &str) -> String {
    let plain = !part.is_empty()
        && part
            .chars()
            .all(|c| !c.is_whitespace() && c != '.' && c != '\u{ab}' && c != '\u{bb}')
        && !part.starts_with(|c: char| c.is_ascii_digit());
    if plain {
        part.to_string()
    } else {
        format!("\u{ab}{part}\u{bb}")
    }
}

/// The dotted name of an identifier written as one token sequence (the
/// source text without its guillemets is the joined name), as Lean prints it.
fn dotted_name(src: &[char], e: &Located<SurfaceExpr>) -> Option<String> {
    let parts = dotted_parts(&e.value)?;
    let text: String = source_text(src, &e.span)
        .chars()
        .filter(|c| *c != '\u{ab}' && *c != '\u{bb}')
        .collect();
    (text == parts.join(".")).then(|| {
        parts
            .iter()
            .map(|p| print_part(p))
            .collect::<Vec<_>>()
            .join(".")
    })
}

/// A natural number literal as Lean prints it (its source text: `0x1F`,
/// `1_000`), when the value OxiLean read is the value of that text; otherwise
/// the mismatch shows.
fn render_nat(src: &[char], e: &Located<SurfaceExpr>, n: u64) -> String {
    let text = source_text(src, &e.span);
    let digits: String = text.chars().filter(|c| *c != '_').collect();
    let lower = digits.to_ascii_lowercase();
    let value = if let Some(h) = lower.strip_prefix("0x") {
        u128::from_str_radix(h, 16).ok()
    } else if let Some(b) = lower.strip_prefix("0b") {
        u128::from_str_radix(b, 2).ok()
    } else if let Some(o) = lower.strip_prefix("0o") {
        u128::from_str_radix(o, 8).ok()
    } else {
        lower.parse::<u128>().ok()
    };
    if value == Some(u128::from(n)) {
        text
    } else {
        format!("(nat {n} read from {text})")
    }
}

/// A binder group as Lean's binder node prints (`(( x y : α ))`,
/// `({ x })`, `([ C α ])`).
fn render_binder_group(src: &[char], group: &[&Binder]) -> String {
    let Some(first) = group.first() else {
        return String::new();
    };
    let (open, close) = match first.info {
        BinderKind::Default => ("(", ")"),
        BinderKind::Implicit => ("{", "}"),
        BinderKind::Instance => ("[", "]"),
        BinderKind::StrictImplicit => ("\u{2983}", "\u{2984}"),
    };
    let names: Vec<&str> = group.iter().map(|b| b.name.as_str()).collect();
    let mut inner = Vec::new();
    let anonymous_instance = first.info == BinderKind::Instance && names == ["_"];
    if !anonymous_instance {
        inner.push(names.join(" "));
    }
    if let Some(ty) = &first.ty {
        if !anonymous_instance {
            inner.push(":".to_string());
        }
        inner.push(render_oxi(src, ty));
    }
    format!("({open} {} {close})", inner.join(" "))
}

/// Binders grouped as written: consecutive binders of one kind sharing one
/// type (the same span) are one group.
fn binder_groups(binders: &[Binder]) -> Vec<Vec<&Binder>> {
    let mut out: Vec<Vec<&Binder>> = Vec::new();
    for b in binders {
        let joins = out.last().and_then(|g| g.last()).is_some_and(|prev| {
            prev.info == b.info
                && match (&prev.ty, &b.ty) {
                    (Some(x), Some(y)) => x.span == y.span,
                    _ => false,
                }
        });
        match out.last_mut() {
            Some(g) if joins => g.push(b),
            _ => out.push(vec![b]),
        }
    }
    out
}

/// A binder of `fun`: Lean's `fun` binder is a term, `(x : α)` a type
/// ascription.
fn render_fun_binder(src: &[char], b: &Binder) -> Option<String> {
    match (&b.ty, &b.info) {
        (None, BinderKind::Default) => Some(b.name.clone()),
        (Some(ty), BinderKind::Default) => {
            Some(format!("(ann {} {})", b.name, render_oxi(src, ty)))
        }
        _ => None,
    }
}

/// The binder and body of `Exists fun b => body` (one level of OxiLean's expansion).
fn exists_level(e: &Located<SurfaceExpr>) -> Option<(&[Binder], &Located<SurfaceExpr>)> {
    let SurfaceExpr::App(f, a) = &e.value else {
        return None;
    };
    if !matches!(&f.value, SurfaceExpr::Var(n) if n == "Exists") {
        return None;
    }
    let SurfaceExpr::Lam(binders, body) = &a.value else {
        return None;
    };
    Some((binders.as_slice(), body))
}

/// `∃ x y, p` / `∃ (x : α), p` as Lean's `∃` node prints. OxiLean expands the binders when it
/// parses (Lean's `expandExplicitBinders`: one `Exists fun …` per binder, all with the span of
/// the `∃` term); Lean's tree holds the unexpanded node, so the levels of one `∃` are joined.
fn render_exists(src: &[char], e: &Located<SurfaceExpr>) -> Option<String> {
    if !source_text(src, &e.span).starts_with('\u{2203}') {
        return None;
    }
    let (first, mut body) = exists_level(e)?;
    let mut owned: Vec<Binder> = first.to_vec();
    while body.span == e.span {
        let Some((more, inner)) = exists_level(body) else {
            break;
        };
        owned.extend(more.iter().cloned());
        body = inner;
    }
    let binders = owned.as_slice();
    if binders.iter().any(|b| b.info != BinderKind::Default) {
        return None;
    }
    let idents: Vec<String> = binders.iter().map(|b| format!("({})", b.name)).collect();
    let groups = binder_groups(binders);
    let bs = match (groups.as_slice(), &binders[0].ty) {
        (_, None) if binders.iter().all(|b| b.ty.is_none()) => format!("(({}))", idents.join(" ")),
        ([_], Some(ty)) => format!("((( {} : {} )))", idents.join(" "), render_oxi(src, ty)),
        _ => return None,
    };
    Some(format!("(\u{2203} {bs} , {})", render_oxi(src, body)))
}

fn render_oxi(src: &[char], e: &Located<SurfaceExpr>) -> String {
    // Only a chain written as one dotted identifier (`(x).f` is a
    // projection in Lean's tree too).
    if let Some(name) = dotted_name(src, e) {
        return name;
    }
    if let Some(out) = render_exists(src, e) {
        return out;
    }
    match &e.value {
        SurfaceExpr::Var(name) => name.clone(),
        SurfaceExpr::Lit(Literal::Nat(n)) => render_nat(src, e, *n),
        SurfaceExpr::Lit(Literal::String(s)) => format!("{s:?}"),
        // Lean prints the literal as written.
        SurfaceExpr::Lit(Literal::Float(_) | Literal::Char(_)) => source_text(src, &e.span),
        SurfaceExpr::Hole => "_".to_string(),
        SurfaceExpr::Sort(SortKind::Type) => "Type".to_string(),
        // OxiLean has no node for a bare `Sort`: it reads it as `Sort 0`,
        // i.e. `Prop`; the source text tells which one was written
        SurfaceExpr::Sort(SortKind::Prop) if source_text(src, &e.span) == "Sort" => {
            "Sort".to_string()
        }
        SurfaceExpr::Sort(SortKind::Prop) => "Prop".to_string(),
        SurfaceExpr::Sort(SortKind::TypeU(u)) => format!("(Type {u})"),
        SurfaceExpr::Sort(SortKind::SortU(u)) => format!("(Sort {u})"),
        SurfaceExpr::App(f, a) => {
            if let SurfaceExpr::App(head, lhs) = &f.value {
                if let SurfaceExpr::Var(name) = &head.value {
                    if LEGACY_BINARY.contains(&name.as_str()) {
                        if let Some(op) = written_as_operator(src, head, name) {
                            return format!(
                                "({} {} {})",
                                render_oxi(src, lhs),
                                op,
                                render_oxi(src, a)
                            );
                        }
                    }
                }
            }
            if let SurfaceExpr::Var(name) = &f.value {
                if LEGACY_UNARY.contains(&name.as_str()) {
                    if let Some(op) = written_as_operator(src, f, name) {
                        return format!("({} {})", op, render_oxi(src, a));
                    }
                }
            }
            let mut args = vec![a.as_ref()];
            let mut head = f.as_ref();
            while let SurfaceExpr::App(inner_f, inner_a) = &head.value {
                if is_legacy_operator(src, head) {
                    break;
                }
                args.push(inner_a);
                head = inner_f;
            }
            args.reverse();
            let rendered: Vec<String> = args.iter().map(|x| render_oxi(src, x)).collect();
            format!("(app {} {})", render_oxi(src, head), rendered.join(" "))
        }
        SurfaceExpr::Pi(binders, body)
            if binders.len() == 1
                && binders[0].name == "_"
                && binders[0].info == BinderKind::Default =>
        {
            match &binders[0].ty {
                Some(ty) => format!(
                    "({} \u{2192} {})",
                    render_oxi(src, ty),
                    render_oxi(src, body)
                ),
                None => "(pi?)".to_string(),
            }
        }
        SurfaceExpr::Proj(inner, field) => format!("(proj {} {})", render_oxi(src, inner), field),
        SurfaceExpr::Ann(a, t) => format!("(ann {} {})", render_oxi(src, a), render_oxi(src, t)),
        SurfaceExpr::Tuple(es) => format!("(tuple {})", render_list(src, es)),
        SurfaceExpr::AnonymousCtor(es) => format!("(\u{27e8}\u{27e9} {})", render_list(src, es)),
        SurfaceExpr::ListLit(es) => format!("(list {})", render_list(src, es)),
        SurfaceExpr::NamedArg(f, name, val) if matches!(f.value, SurfaceExpr::Hole) => {
            format!("(named {} {})", name, render_oxi(src, val))
        }
        SurfaceExpr::Lam(binders, body)
            if binders
                .iter()
                .all(|b| b.ty.is_none() && b.info == BinderKind::Default) =>
        {
            let names: Vec<&str> = binders.iter().map(|b| b.name.as_str()).collect();
            format!("(fun {} {})", names.join(" "), render_oxi(src, body))
        }
        SurfaceExpr::Pi(binders, body)
            if binders
                .iter()
                .all(|b| b.ty.is_none() && b.info == BinderKind::Default) =>
        {
            let names: Vec<&str> = binders.iter().map(|b| b.name.as_str()).collect();
            format!("(\u{2200} {} {})", names.join(" "), render_oxi(src, body))
        }
        SurfaceExpr::Lam(binders, body) => {
            let rendered: Option<Vec<String>> =
                binders.iter().map(|b| render_fun_binder(src, b)).collect();
            match rendered {
                Some(bs) => format!("(fun {} {})", bs.join(" "), render_oxi(src, body)),
                None => "(?Lam)".to_string(),
            }
        }
        SurfaceExpr::Pi(binders, body) if source_text(src, &e.span).starts_with('\u{2200}') => {
            let groups: Vec<String> = binder_groups(binders)
                .iter()
                .map(|g| match g.as_slice() {
                    [b] if b.ty.is_none() && b.info == BinderKind::Default => b.name.clone(),
                    _ => render_binder_group(src, g),
                })
                .collect();
            format!("(\u{2200} {} {})", groups.join(" "), render_oxi(src, body))
        }
        SurfaceExpr::If(c, t, f) => format!(
            "(if {} then {} else {})",
            render_oxi(src, c),
            render_oxi(src, t),
            render_oxi(src, f)
        ),
        SurfaceExpr::Notation(app) => render_notation(src, app),
        other => format!("(?{})", variant_name(other)),
    }
}

fn is_legacy_operator(src: &[char], e: &Located<SurfaceExpr>) -> bool {
    match &e.value {
        SurfaceExpr::App(f, _) => match &f.value {
            SurfaceExpr::App(head, _) => matches!(&head.value, SurfaceExpr::Var(n)
                if LEGACY_BINARY.contains(&n.as_str()) && written_as_operator(src, head, n).is_some()),
            SurfaceExpr::Var(n) => {
                LEGACY_UNARY.contains(&n.as_str()) && written_as_operator(src, f, n).is_some()
            }
            _ => false,
        },
        _ => false,
    }
}

fn render_list(src: &[char], es: &[Located<SurfaceExpr>]) -> String {
    es.iter()
        .map(|x| render_oxi(src, x))
        .collect::<Vec<_>>()
        .join(" ")
}

fn render_notation(src: &[char], app: &NotationApp) -> String {
    let mut parts = Vec::new();
    let mut args = app.args.iter();
    for item in &app.def.items {
        match item {
            NotationItem::Atom(atom) => parts.push(norm_atom(atom.text())),
            NotationItem::Term { .. } => {
                if let Some(arg) = args.next() {
                    parts.push(render_oxi(src, arg));
                }
            }
        }
    }
    format!("({})", parts.join(" "))
}

fn variant_name(e: &SurfaceExpr) -> String {
    let dbg = format!("{e:?}");
    dbg.split(['(', ' ', '{']).next().unwrap_or("").to_string()
}

// ---------------------------------------------------------------------------
// Running OxiLean
// ---------------------------------------------------------------------------

/// The environment after the preamble commands of a group, read by the
/// parser itself ([`Parser::from_source`]): notation commands, `namespace`,
/// `section`, `end` and `open` go through the same code as in a file. A
/// block still open at the end of the preamble (`namespace N` before the
/// terms that are inside it) is not an error.
fn env_after(preamble: &str) -> Result<SyntaxEnv, String> {
    let mut parser = Parser::from_source(preamble);
    let mut errors = Vec::new();
    while !parser.is_eof() {
        if let Err(e) = parser.parse_decl() {
            let open_block = parser.is_eof() && e.to_string().contains("`end`");
            if !open_block {
                errors.push(e.to_string());
                parser.advance();
            }
        }
    }
    if errors.is_empty() {
        Ok(parser.env().clone())
    } else {
        Err(errors.join("; "))
    }
}

/// Append one preamble command (`set_option` changes no syntax and is not
/// read) and return the environment after the preamble so far.
fn apply_command(preamble: &mut String, cmd: &str) -> Result<SyntaxEnv, String> {
    if !cmd.trim_start().starts_with("set_option") {
        preamble.push_str(cmd);
        preamble.push('\n');
    }
    env_after(preamble)
}

/// OxiLean's result for a term: the rendered tree or `ERROR …`.
fn run_oxi(env: &SyntaxEnv, term: &str) -> String {
    let tokens = Lexer::with_env(term, env).tokenize();
    if let Some(tok) = tokens
        .iter()
        .find(|t| matches!(t.kind, TokenKind::Error(_)))
    {
        return format!("ERROR lexer: {}", tok.kind);
    }
    let mut parser = Parser::with_env(tokens, env);
    match parser.parse_expr() {
        Ok(expr) if parser.is_eof() => {
            let src: Vec<char> = term.chars().collect();
            render_oxi(&src, &expr)
        }
        Ok(_) => "ERROR not consumed to the end".to_string(),
        Err(e) => format!("ERROR {e}"),
    }
}

#[test]
fn oxilean_matches_lean() {
    let groups = read_cases();
    let expected = read_expected();
    let mut total = 0usize;
    let mut failures: Vec<String> = Vec::new();
    let mut deliberate_hit = 0usize;
    for group in &groups {
        let mut env = SyntaxEnv::core();
        let mut preamble = String::new();
        for line in &group.lines {
            match line {
                Line::Command(cmd) => match apply_command(&mut preamble, cmd) {
                    Ok(next) => env = next,
                    Err(e) => {
                        failures.push(format!("[{}] command `{cmd}` rejected: {e}", group.name))
                    }
                },
                Line::Term(index, term) => {
                    total += 1;
                    let Some((lean_term, lean)) = expected.get(&(group.name.clone(), *index))
                    else {
                        failures.push(format!(
                            "[{}] #{index} `{term}`: no Lean result (regenerate the data)",
                            group.name
                        ));
                        continue;
                    };
                    if lean_term != term {
                        failures.push(format!(
                            "[{}] #{index}: data is for `{lean_term}`, case is `{term}` (regenerate)",
                            group.name
                        ));
                        continue;
                    }
                    let lean_norm = if lean.starts_with("ERROR") {
                        "ERROR".to_string()
                    } else {
                        match parse_tree(lean) {
                            Ok(tree) => norm_lean(&tree),
                            Err(e) => {
                                failures.push(format!("[{}] bad Lean tree: {e}", group.name));
                                continue;
                            }
                        }
                    };
                    let oxi = run_oxi(&env, term);
                    let oxi_norm = if oxi.starts_with("ERROR") {
                        "ERROR".to_string()
                    } else {
                        oxi.clone()
                    };
                    let deliberate = DELIBERATE
                        .iter()
                        .any(|(g, t, _)| *g == group.name && *t == term);
                    if deliberate {
                        deliberate_hit += 1;
                        if lean_norm == oxi_norm {
                            failures.push(format!(
                                "[{}] `{term}` is listed as a deliberate difference but agrees with Lean",
                                group.name
                            ));
                        }
                        continue;
                    }
                    if lean_norm != oxi_norm {
                        let mut msg = String::new();
                        let _ = write!(
                            msg,
                            "[{}] `{term}`\n    lean:    {lean_norm}\n    oxilean: {oxi}",
                            group.name
                        );
                        if lean_norm == "ERROR" {
                            let _ = write!(msg, "\n    ({lean})");
                        }
                        failures.push(msg);
                    }
                }
            }
        }
    }
    assert_eq!(
        deliberate_hit,
        DELIBERATE.len(),
        "every deliberate difference must name an existing case"
    );
    assert!(
        total >= 400,
        "the oracle needs at least 400 cases, has {total}"
    );
    assert!(
        failures.is_empty(),
        "{} of {total} oracle cases disagree with Lean:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

// ---------------------------------------------------------------------------
// Regenerating the data with real Lean
// ---------------------------------------------------------------------------

/// A Lean string literal for `s`.
fn lean_string(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

/// The Lean file of a group: the header, then the commands, with one
/// `#eval oracleProbe [...]` per run of terms.
fn lean_file(header: &str, group: &Group) -> String {
    let mut out = String::from(header);
    out.push('\n');
    let mut batch: Vec<(usize, &str)> = Vec::new();
    let flush = |batch: &mut Vec<(usize, &str)>, out: &mut String| {
        if batch.is_empty() {
            return;
        }
        let items: Vec<String> = batch
            .iter()
            .map(|(i, t)| format!("({i}, {})", lean_string(t)))
            .collect();
        let _ = writeln!(out, "#eval oracleProbe [{}]", items.join(", "));
        batch.clear();
    };
    for line in &group.lines {
        match line {
            Line::Command(cmd) => {
                flush(&mut batch, &mut out);
                out.push_str(cmd);
                out.push('\n');
            }
            Line::Term(i, t) => batch.push((*i, t)),
        }
    }
    flush(&mut batch, &mut out);
    out
}

#[test]
#[ignore = "runs real Lean (OXILEAN_LEAN_BIN) and rewrites tests/oracle/expected.tsv"]
fn regenerate_oracle_data() {
    let Ok(lean) = std::env::var("OXILEAN_LEAN_BIN") else {
        panic!("set OXILEAN_LEAN_BIN to the Lean binary (Lean v4.37.0-rc1)");
    };
    let header = match std::fs::read_to_string(oracle_dir().join("canon.lean")) {
        Ok(h) => h,
        Err(e) => panic!("cannot read canon.lean: {e}"),
    };
    let groups = read_cases();
    let work = std::env::temp_dir().join(format!("oxilean-oracle-{}", std::process::id()));
    if let Err(e) = std::fs::create_dir_all(&work) {
        panic!("cannot create {}: {e}", work.display());
    }
    let mut data = String::from(
        "# Lean v4.37.0-rc1 syntax trees of tests/oracle/cases.txt (group, index, term, tree).\n\
         # Generated by `regenerate_oracle_data` in tests/oracle_test.rs; do not edit.\n",
    );
    let mut problems = Vec::new();
    for (gi, group) in groups.iter().enumerate() {
        let file = work.join(format!("group{gi}.lean"));
        if let Err(e) = std::fs::write(&file, lean_file(&header, group)) {
            panic!("cannot write {}: {e}", file.display());
        }
        let output = match std::process::Command::new(&lean).arg(&file).output() {
            Ok(o) => o,
            Err(e) => panic!("cannot run {lean}: {e}"),
        };
        let stdout = String::from_utf8_lossy(&output.stdout);
        let mut results: HashMap<usize, String> = HashMap::new();
        for line in stdout.lines() {
            if let Some(rest) = line.strip_prefix("@@ORACLE\t") {
                if let Some((index, tree)) = rest.split_once('\t') {
                    if let Ok(index) = index.parse::<usize>() {
                        results.insert(index, tree.to_string());
                    }
                }
            } else if line.contains("error") {
                problems.push(format!("[{}] {line}", group.name));
            }
        }
        for line in &group.lines {
            if let Line::Term(i, t) = line {
                match results.get(i) {
                    Some(tree) => {
                        let _ = writeln!(data, "{}\t{i}\t{t}\t{tree}", group.name);
                    }
                    None => problems.push(format!("[{}] no result for `{t}`", group.name)),
                }
            }
        }
    }
    let _ = std::fs::remove_dir_all(&work);
    if let Err(e) = std::fs::write(oracle_dir().join("expected.tsv"), data) {
        panic!("cannot write expected.tsv: {e}");
    }
    assert!(
        problems.is_empty(),
        "Lean reported problems:\n{}",
        problems.join("\n")
    );
}
