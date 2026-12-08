//! **The case language** of the engine oracles: a small subset of Lean's term syntax that is
//! valid Lean as it is written (the Lean file of the fixture contains the case texts verbatim)
//! and that this module evaluates **through the engine algebra**.
//!
//! Grammar: an application `f a b …` of atoms; an atom is `( … )`, a string `"…"`, a character
//! `'c'`, a natural number, `⟨n⟩` (a `String.Pos.Raw`), a name literal `` `a.b ``, `true`,
//! `false`, a list `["a", "b"]` or `#["a", "b"]` of strings, or an identifier.
//!
//! **Structure values** (W10 step S0c1b, for the parameters of Verso's functions, decision N5.2
//! point 1: `Lean.Doc.Parser.documentFn {}`), written as Lean writes them:
//!
//! * a structure instance `{}` or `{ f := v, g := w }` (fields in the written order; a field
//!   the literal does not give is absent: Lean's default is applied by the port's own type);
//! * `none`, and `some v` (an application of `some` to one argument);
//! * a list or array literal of any elements `[a, b]`, `#[a, b]` (a literal of strings only,
//!   and the empty one, stay the list of strings above);
//! * the anonymous constructor `⟨a, b⟩` (with one natural number, `⟨n⟩`, it stays the position);
//! * a constructor application in the leading-dot form `.c`, `.c a b` (Lean resolves the
//!   constructor against the expected type; a constructor written with its full name is an
//!   identifier like any other);
//! * a type ascription `(v : T)` (the type is kept as text for the Lean side; the value is
//!   `v`'s).
//!
//! **Identifiers** are read as Lean's tokenizer reads them where the case language could
//! otherwise cut them (W10 step S0e): a quote after the first character continues the
//! identifier (`atomicFn'`, Lean's `isIdRest`; a character literal `'a'` is a quote at the start
//! of an atom), and a component in guillemets is one piece whatever it contains
//! (`Lean.Html.Syntax.«html%»`, `«term_::_»`, `«a (b»`).
//!
//! **Character predicates** (`Char → Bool`, S0e): the functions of the token reader that take
//! one (`satisfyFn`, `takeWhileFn`, `takeWhile1Fn`, `takeUntilFn`) accept what
//! [`oxilean_syntax::native::registry::char_predicate`] reads: a predicate of Lean's `Char`
//! (`Char.isDigit`, `Char.isAlpha`, `Char.isWhitespace`), a `Char → Bool` function value of the
//! grammar data by its id, or a predicate a family declares (a value the native harness's
//! reading of identifiers produces, `tests/native/harness/expr.rs`).
//!
//! [`print`] writes an expression back as text that [`parse`] reads to the same expression.
//! An identifier `x` means what `open Lean Parser` makes of it: the native function value
//! `Lean.Parser.x` when that is an id of [`oxilean_syntax::grammar::NATIVE_FUNCTIONS`] or (phase
//! 3d) of [`oxilean_syntax::grammar::PARSER_FN_MAPS`], a function of the token reader for the
//! few `ParserFn`-level names of [`BUILTINS`], otherwise the constant `Lean.Parser.x` evaluated
//! by the compiler (its `def` record, or the native through
//! [`oxilean_syntax::engine::EngineAlgebra`]). `adaptCacheableContext f p` takes for `f` one of
//! the program's context functions (`ctxPrec n`, `ctxForbid "tk"`, `ctxSaved n`) and builds the
//! engine's combinator with the same function written in Rust.

use oxilean_syntax::engine::fnmap::{adapt_cacheable_context, with_fn};
use oxilean_syntax::engine::EngineAlgebra;
use oxilean_syntax::grammar::{
    native_function, parser_fn_map_function, Compiler, Grammar, GrammarCompiler, Value,
};
use oxilean_syntax::name::Name;
use oxilean_syntax::native::registry;
use oxilean_syntax::parser::{
    adapt_uncacheable_context_fn, CacheableParserContext, Parser, ParserContextCore, ParserFn,
};
use oxilean_syntax::syntax::BytePos;
use oxilean_syntax::token::basic::{
    ch_fn, raw_fn, satisfy_fn, str_aux, take_until_fn, take_while1_fn, take_while_fn,
};
use oxilean_syntax::token::Token;
use std::sync::Arc;

/// The compiler the cases are evaluated with.
pub type EngineCompiler = Compiler<EngineAlgebra, Arc<Grammar>>;

/// A parsed case expression.
#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    /// `f a b …`.
    App(Box<Expr>, Vec<Expr>),
    /// An identifier.
    Ident(String),
    /// A string literal (unescaped).
    Str(String),
    /// A character literal.
    Char(char),
    /// A natural number that fits 64 bits.
    Nat(u64),
    /// A natural number beyond 64 bits (Lean's `Nat` has no bound; the case `v1b-ci-huge-nat`
    /// of the native family `verso`): read with the crate's decoder of Lean's natural literals
    /// ([`oxilean_syntax::syntax::lit::decode_nat_lit_val`]), evaluated to
    /// [`Value::BigNat`]. A natural that fits 64 bits is always [`Expr::Nat`].
    BigNat(oxilean_syntax::syntax::lit::Nat),
    /// `⟨n⟩`.
    Pos(usize),
    /// `` `a.b ``.
    Name(String),
    /// `true` / `false`.
    Bool(bool),
    /// `["a", …]` / `#["a", …]` (strings only, or empty).
    Strs(Vec<String>),
    /// `{ f := v, … }` (fields in the written order).
    Struct(Vec<(String, Expr)>),
    /// `none` / `some v`.
    Opt(Option<Box<Expr>>),
    /// `[a, …]` (`array`: `#[a, …]`) with an element that is not a string.
    List {
        /// Written `#[…]`.
        array: bool,
        /// The elements.
        items: Vec<Expr>,
    },
    /// `.c a b …` (the constructor's name as written, without the dot).
    Ctor(String, Vec<Expr>),
    /// `⟨a, b, …⟩` (not a single natural number).
    Anon(Vec<Expr>),
    /// `(v : T)`: the value and the type's text.
    Ascribed(Box<Expr>, String),
}

thread_local! {
    /// The planted fault of the reader (S0c1b): a structure instance loses its last field.
    /// Switched on by the round-trip test of the harness only, on its own thread.
    pub static READER_DROPS_A_FIELD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

thread_local! {
    /// The planted fault of the name reader (S0e): a guillemet is an ordinary character of a
    /// word again, so a component that holds a space, a bracket or a colon is cut there.
    /// Switched on by the reader's own test only, on its own thread.
    pub static GUILLEMETS_ARE_PLAIN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

struct Reader<'a> {
    chars: Vec<char>,
    i: usize,
    text: &'a str,
}

impl Reader<'_> {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.i).copied()
    }

    fn skip_ws(&mut self) {
        while self.peek().is_some_and(char::is_whitespace) {
            self.i += 1;
        }
    }

    fn fail(&self, what: &str) -> String {
        format!("{what} at {} in {:?}", self.i, self.text)
    }

    fn expect(&mut self, c: char) -> Result<(), String> {
        self.skip_ws();
        if self.peek() == Some(c) {
            self.i += 1;
            Ok(())
        } else {
            Err(self.fail(&format!("expected {c:?}")))
        }
    }

    fn string(&mut self) -> Result<String, String> {
        self.expect('"')?;
        let mut out = String::new();
        loop {
            match self.peek() {
                None => return Err(self.fail("unterminated string")),
                Some('"') => {
                    self.i += 1;
                    return Ok(out);
                }
                Some('\\') => {
                    self.i += 1;
                    let c = self.peek().ok_or_else(|| self.fail("escape"))?;
                    self.i += 1;
                    // Lean's escapes `\n`, `\t`, `\r` (`Lean.Syntax.decodeQuotedChar`,
                    // `Init/Meta/Defs.lean:1106-1125`; `\\`, `\"`, `\'` are the character
                    // itself); the carriage return added at the merge of `html` (its author's
                    // `rawSymbol "\r"`, and Verso's quotation cases). `\x`, `\u` are not
                    // read: no case writes them.
                    out.push(match c {
                        'n' => '\n',
                        't' => '\t',
                        'r' => '\r',
                        other => other,
                    });
                }
                Some(c) => {
                    self.i += 1;
                    out.push(c);
                }
            }
        }
    }

    fn atom_end(c: char) -> bool {
        c.is_whitespace() || matches!(c, '(' | ')' | '[' | ']' | ',' | '⟩' | '{' | '}' | ':')
    }

    /// The text of a type after `:` up to the `)` that closes the ascription.
    fn type_text(&mut self) -> Result<String, String> {
        let start = self.i;
        let mut depth = 0usize;
        loop {
            match self.peek() {
                None => return Err(self.fail("unclosed type ascription")),
                Some(')') if depth == 0 => break,
                Some('(' | '[' | '{' | '⟨') => depth += 1,
                Some(')' | ']' | '}' | '⟩') => depth = depth.saturating_sub(1),
                Some(_) => {}
            }
            self.i += 1;
        }
        let ty: String = self.chars[start..self.i].iter().collect();
        let ty = ty.trim().to_owned();
        if ty.is_empty() {
            return Err(self.fail("empty type in an ascription"));
        }
        Ok(ty)
    }

    /// Comma-separated expressions up to `close` (consumed).
    fn items(&mut self, close: char) -> Result<Vec<Expr>, String> {
        let mut items = Vec::new();
        loop {
            self.skip_ws();
            if self.peek() == Some(close) {
                self.i += 1;
                return Ok(items);
            }
            if !items.is_empty() {
                self.expect(',')?;
                self.skip_ws();
            }
            items.push(self.app()?);
            self.skip_ws();
            if self.peek() != Some(',') && self.peek() != Some(close) {
                return Err(self.fail(&format!("expected ',' or {close:?}")));
            }
        }
    }

    /// `{ f := v, … }` after the `{`.
    fn structure(&mut self) -> Result<Expr, String> {
        let mut fields = Vec::new();
        loop {
            self.skip_ws();
            if self.peek() == Some('}') {
                self.i += 1;
                break;
            }
            if !fields.is_empty() {
                self.expect(',')?;
                self.skip_ws();
            }
            let name = self.word();
            if name.is_empty() {
                return Err(self.fail("expected a field name"));
            }
            self.expect(':')?;
            if self.peek() != Some('=') {
                return Err(self.fail("expected ':='"));
            }
            self.i += 1;
            fields.push((name, self.app()?));
            self.skip_ws();
            if self.peek() != Some(',') && self.peek() != Some('}') {
                return Err(self.fail("expected ',' or '}'"));
            }
        }
        if READER_DROPS_A_FIELD.with(std::cell::Cell::get) {
            fields.pop();
        }
        Ok(Expr::Struct(fields))
    }

    /// A word: up to the next character that ends an atom. A component in guillemets
    /// (`«html%»`, `«term_::_»`) is read up to its closing guillemet whatever it contains, as
    /// Lean's tokenizer reads an escaped identifier component (S0e). A quote inside a word
    /// stays in it (`atomicFn'`: Lean's `isIdRest`); a character literal starts an atom.
    fn word(&mut self) -> String {
        let start = self.i;
        while let Some(c) = self.peek() {
            if c == '«' && !GUILLEMETS_ARE_PLAIN.with(std::cell::Cell::get) {
                self.i += 1;
                while self.peek().is_some_and(|c| c != '»') {
                    self.i += 1;
                }
                if self.peek().is_some() {
                    self.i += 1;
                }
            } else if Self::atom_end(c) {
                break;
            } else {
                self.i += 1;
            }
        }
        self.chars[start..self.i].iter().collect()
    }

    fn atom(&mut self) -> Result<Option<Expr>, String> {
        self.skip_ws();
        let Some(c) = self.peek() else {
            return Ok(None);
        };
        Ok(Some(match c {
            ')' | ']' | ',' | '}' | ':' | '⟩' => return Ok(None),
            '(' => {
                self.i += 1;
                let e = self.app()?;
                self.skip_ws();
                if self.peek() == Some(':') {
                    self.i += 1;
                    let ty = self.type_text()?;
                    self.expect(')')?;
                    Expr::Ascribed(Box::new(e), ty)
                } else {
                    self.expect(')')?;
                    e
                }
            }
            '{' => {
                self.i += 1;
                self.structure()?
            }
            '"' => Expr::Str(self.string()?),
            '\'' => {
                self.i += 1;
                let mut c = self.peek().ok_or_else(|| self.fail("char"))?;
                self.i += 1;
                if c == '\\' {
                    let e = self.peek().ok_or_else(|| self.fail("char escape"))?;
                    self.i += 1;
                    c = match e {
                        'n' => '\n',
                        't' => '\t',
                        'r' => '\r',
                        other => other,
                    };
                }
                self.expect('\'')?;
                Expr::Char(c)
            }
            '⟨' => {
                self.i += 1;
                let items = self.items('⟩')?;
                match items.as_slice() {
                    [Expr::Nat(n)] => {
                        Expr::Pos(usize::try_from(*n).map_err(|e| self.fail(&format!("{e}")))?)
                    }
                    _ => Expr::Anon(items),
                }
            }
            '`' => {
                self.i += 1;
                Expr::Name(self.word())
            }
            '[' | '#' => {
                let array = c == '#';
                if array {
                    self.i += 1;
                }
                self.expect('[')?;
                let items = self.items(']')?;
                if items.iter().all(|e| matches!(e, Expr::Str(_))) {
                    Expr::Strs(
                        items
                            .into_iter()
                            .filter_map(|e| match e {
                                Expr::Str(s) => Some(s),
                                _ => None,
                            })
                            .collect(),
                    )
                } else {
                    Expr::List { array, items }
                }
            }
            '.' => {
                self.i += 1;
                let w = self.word();
                if w.is_empty() {
                    return Err(self.fail("expected a constructor name after '.'"));
                }
                Expr::Ctor(w, Vec::new())
            }
            d if d.is_ascii_digit() => {
                let w = self.word();
                let n = oxilean_syntax::syntax::lit::decode_nat_lit_val(&w)
                    .ok_or_else(|| self.fail(&format!("{w:?} is no natural literal")))?;
                match n.to_u64() {
                    Some(v) => Expr::Nat(v),
                    None => Expr::BigNat(n),
                }
            }
            _ => match self.word().as_str() {
                "" => return Err(self.fail("unexpected character")),
                "true" => Expr::Bool(true),
                "false" => Expr::Bool(false),
                "none" => Expr::Opt(None),
                w => Expr::Ident(w.to_owned()),
            },
        }))
    }

    fn app(&mut self) -> Result<Expr, String> {
        let head = self
            .atom()?
            .ok_or_else(|| self.fail("expected an expression"))?;
        let mut args = Vec::new();
        while let Some(a) = self.atom()? {
            args.push(a);
        }
        Ok(match (head, args.len()) {
            (head, 0) => head,
            (Expr::Ident(h), 1) if h == "some" => Expr::Opt(args.pop().map(Box::new)),
            (Expr::Ctor(c, first), _) if first.is_empty() => Expr::Ctor(c, args),
            (head, _) => Expr::App(Box::new(head), args),
        })
    }
}

fn escape_into(out: &mut String, c: char, quote: char) {
    match c {
        '\n' => out.push_str("\\n"),
        '\t' => out.push_str("\\t"),
        '\r' => out.push_str("\\r"),
        '\\' => out.push_str("\\\\"),
        c if c == quote => {
            out.push('\\');
            out.push(c);
        }
        c => out.push(c),
    }
}

fn print_str(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        escape_into(&mut out, c, '"');
    }
    out.push('"');
    out
}

/// Whether the printed form of `e` is one atom (needs no parentheses as an argument).
fn atomic(e: &Expr) -> bool {
    match e {
        Expr::App(..) => false,
        Expr::Opt(Some(_)) => false,
        Expr::Ctor(_, args) => args.is_empty(),
        _ => true,
    }
}

fn print_arg(e: &Expr) -> String {
    if atomic(e) {
        print(e)
    } else {
        format!("({})", print(e))
    }
}

fn joined(items: &[Expr]) -> String {
    items.iter().map(print).collect::<Vec<_>>().join(", ")
}

/// Writes an expression in the case language ([`parse`] reads it back to the same expression).
pub fn print(e: &Expr) -> String {
    match e {
        Expr::App(head, args) => {
            let mut out = print_arg(head);
            for a in args {
                out.push(' ');
                out.push_str(&print_arg(a));
            }
            out
        }
        Expr::Ident(x) => x.clone(),
        Expr::Str(s) => print_str(s),
        Expr::Char(c) => {
            let mut out = String::from("'");
            escape_into(&mut out, *c, '\'');
            out.push('\'');
            out
        }
        Expr::Nat(n) => n.to_string(),
        Expr::BigNat(n) => n.to_string(),
        Expr::Pos(n) => format!("⟨{n}⟩"),
        Expr::Name(n) => format!("`{n}"),
        Expr::Bool(b) => b.to_string(),
        Expr::Strs(v) => format!(
            "[{}]",
            v.iter()
                .map(|s| print_str(s))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Expr::Struct(fields) if fields.is_empty() => "{}".to_owned(),
        Expr::Struct(fields) => format!(
            "{{ {} }}",
            fields
                .iter()
                .map(|(f, v)| format!("{f} := {}", print(v)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Expr::Opt(None) => "none".to_owned(),
        Expr::Opt(Some(v)) => format!("some {}", print_arg(v)),
        Expr::List { array, items } => {
            format!("{}[{}]", if *array { "#" } else { "" }, joined(items))
        }
        Expr::Ctor(c, args) => {
            let mut out = format!(".{c}");
            for a in args {
                out.push(' ');
                out.push_str(&print_arg(a));
            }
            out
        }
        Expr::Anon(items) => format!("⟨{}⟩", joined(items)),
        Expr::Ascribed(v, ty) => format!("({} : {ty})", print(v)),
    }
}

/// Parses a case expression.
pub fn parse(text: &str) -> Result<Expr, String> {
    let mut r = Reader {
        chars: text.chars().collect(),
        i: 0,
        text,
    };
    let e = r.app()?;
    r.skip_ws();
    if r.i != r.chars.len() {
        return Err(r.fail("trailing text"));
    }
    Ok(e)
}

/// The `ParserFn`-level names a case may use (functions of the token reader, as Lean's
/// `Lean.Parser` has them), with their arities.
pub const BUILTINS: &[(&str, usize)] = &[
    ("rawFn", 2),
    ("chFn", 2),
    ("strAux", 3),
    ("satisfyFn", 2),
    ("takeWhileFn", 1),
    ("takeWhile1Fn", 2),
    ("takeUntilFn", 1),
];

/// The character predicate a value denotes: the registry's one reading
/// ([`registry::char_predicate`]: a predicate of Lean's `Char`, a `Char → Bool` function value
/// of the grammar data, or a predicate a family declares; S0e).
fn char_predicate(v: &Value<Parser>) -> Result<registry::CharPredicate, String> {
    registry::char_predicate(v).map_err(|e| e.to_string())
}

fn parser_fn(v: &Value<Parser>) -> Result<ParserFn, String> {
    match v {
        Value::Parser(p) => Ok(p.func.clone()),
        other => Err(format!("expected a parser function, found {other:?}")),
    }
}

fn as_str(v: &Value<Parser>) -> Result<String, String> {
    match v {
        Value::Str(s) => Ok(s.to_string()),
        other => Err(format!("expected a string, found {other:?}")),
    }
}

fn as_bool(v: &Value<Parser>) -> Result<bool, String> {
    match v {
        Value::Bool(b) => Ok(*b),
        other => Err(format!("expected a Boolean, found {other:?}")),
    }
}

/// A builtin applied to its arguments (a parser with the default information).
fn builtin(name: &str, args: &[Value<Parser>]) -> Result<Value<Parser>, String> {
    let f: ParserFn = match name {
        "rawFn" => raw_fn(parser_fn(&args[0])?, as_bool(&args[1])?),
        "chFn" => match &args[0] {
            Value::Char(c) => ch_fn(*c, as_bool(&args[1])?),
            other => return Err(format!("chFn: expected a character, found {other:?}")),
        },
        "strAux" => {
            let (sym, msg) = (as_str(&args[0])?, as_str(&args[1])?);
            let j = match &args[2] {
                Value::Nat(n) => usize::try_from(*n).map_err(|e| e.to_string())?,
                other => return Err(format!("strAux: expected a position, found {other:?}")),
            };
            Arc::new(move |c, s| str_aux(&sym, &msg, j, c, s))
        }
        "satisfyFn" => {
            let (p, msg) = (char_predicate(&args[0])?, as_str(&args[1])?);
            Arc::new(move |c, s| satisfy_fn(&*p, &msg, c, s))
        }
        "takeWhileFn" => {
            let p = char_predicate(&args[0])?;
            Arc::new(move |c, s| take_while_fn(&*p, c, s))
        }
        "takeWhile1Fn" => {
            let (p, msg) = (char_predicate(&args[0])?, as_str(&args[1])?);
            Arc::new(move |c, s| take_while1_fn(&*p, &msg, c, s))
        }
        "takeUntilFn" => {
            let p = char_predicate(&args[0])?;
            Arc::new(move |c, s| take_until_fn(&*p, c, s))
        }
        other => return Err(format!("no builtin {other}")),
    };
    Ok(Value::Parser(Parser::from_fn(move |c, s| f(c, s))))
}

/// The special form `adaptCacheableContext f p` applied to the value of `p` (`f` one of the
/// context functions `ctxPrec n`, `ctxForbid tk`, `ctxSaved n`, …, read as written). Apart from
/// [`eval`] so that the native harness can evaluate `p` with its own reading of identifiers.
pub fn adapt_form(f: &Expr, p: Value<Parser>) -> Result<Value<Parser>, String> {
    let p = p
        .into_parser()
        .map_err(|e| format!("adaptCacheableContext: {e}"))?;
    Ok(Value::Parser(adapt_cacheable_context(context_map(f)?, p)))
}

/// The special form `withTokenAdded tk p` applied to the value of `p` (see [`adapt_form`]).
pub fn token_added_form(tk: &str, p: Value<Parser>) -> Result<Value<Parser>, String> {
    let p = p
        .into_parser()
        .map_err(|e| format!("withTokenAdded: {e}"))?;
    Ok(Value::Parser(with_token_added(tk, p)))
}

/// A function of [`BUILTINS`] applied to evaluated arguments (the arity checked).
pub fn builtin_applied(name: &str, args: &[Value<Parser>]) -> Result<Value<Parser>, String> {
    match BUILTINS.iter().find(|(n, _)| *n == name) {
        Some((_, arity)) if args.len() == *arity => builtin(name, args),
        Some((_, arity)) => Err(format!("{name} takes {arity} arguments")),
        None => Err(format!("no builtin {name}")),
    }
}

/// Evaluates a case expression with `compiler`.
pub fn eval(compiler: &EngineCompiler, e: &Expr) -> Result<Value<Parser>, String> {
    match e {
        Expr::Str(s) => Ok(Value::Str(Arc::from(s.as_str()))),
        Expr::Char(c) => Ok(Value::Char(*c)),
        Expr::Nat(n) => Ok(Value::Nat(*n)),
        Expr::BigNat(n) => Ok(Value::BigNat(Arc::new(n.clone()))),
        Expr::Pos(n) => Ok(Value::Nat(*n as u64)),
        Expr::Name(n) => Ok(Value::Name(Name::dotted(n))),
        Expr::Bool(b) => Ok(Value::Bool(*b)),
        Expr::Strs(v) => Ok(Value::Strs(
            v.iter()
                .map(|s| Arc::from(s.as_str()))
                .collect::<Vec<_>>()
                .into(),
        )),
        Expr::Ident(x) => ident(compiler, x, &[]),
        Expr::Struct(_)
        | Expr::Opt(_)
        | Expr::List { .. }
        | Expr::Ctor(..)
        | Expr::Anon(_)
        | Expr::Ascribed(..) => structure_value(e, &|x| eval(compiler, x)),
        Expr::App(head, args) if **head == Expr::Ident("adaptCacheableContext".to_owned()) => {
            let [f, p] = args.as_slice() else {
                return Err("adaptCacheableContext takes 2 arguments".to_owned());
            };
            adapt_form(f, eval(compiler, p)?)
        }
        Expr::App(head, args) if **head == Expr::Ident("withTokenAdded".to_owned()) => {
            let [Expr::Str(tk), p] = args.as_slice() else {
                return Err("withTokenAdded takes a string and a parser".to_owned());
            };
            token_added_form(tk, eval(compiler, p)?)
        }
        Expr::App(head, args) => {
            let args: Vec<Value<Parser>> = args
                .iter()
                .map(|a| eval(compiler, a))
                .collect::<Result<_, _>>()?;
            match &**head {
                Expr::Ident(x) => ident(compiler, x, &args),
                other => Err(format!("cannot apply {other:?}")),
            }
        }
    }
}

/// The value of a structure form ([`Expr::Struct`], [`Expr::Opt`], [`Expr::List`],
/// [`Expr::Ctor`], [`Expr::Anon`], [`Expr::Ascribed`]), its parts evaluated by `sub` (the engine's
/// evaluator or the native harness's). Another expression is an error.
pub fn structure_value<E>(
    e: &Expr,
    sub: &dyn Fn(&Expr) -> Result<Value<Parser>, E>,
) -> Result<Value<Parser>, E>
where
    E: From<String>,
{
    let all = |items: &[Expr]| -> Result<Vec<Value<Parser>>, E> { items.iter().map(sub).collect() };
    Ok(match e {
        Expr::Struct(fields) => Value::Struct(
            fields
                .iter()
                .map(|(f, v)| Ok((Arc::from(f.as_str()), sub(v)?)))
                .collect::<Result<Vec<_>, E>>()?
                .into(),
        ),
        Expr::Opt(None) => Value::Opt(None),
        Expr::Opt(Some(v)) => Value::Opt(Some(Arc::new(sub(v)?))),
        Expr::List { items, .. } => Value::List(all(items)?.into()),
        Expr::Ctor(c, args) => Value::Ctor(Name::dotted(c), all(args)?.into()),
        Expr::Anon(items) => Value::Ctor(Name::default(), all(items)?.into()),
        Expr::Ascribed(v, _) => sub(v)?,
        other => return Err(E::from(format!("not a structure form: {other:?}"))),
    })
}

/// The program's `withTokenAdded tk p` (`tests/engine/quot.rs`): `withFn
/// (adaptUncacheableContextFn fun c => { c with tokens := c.tokens.insert tk tk }) p`, built
/// with the engine's [`with_fn`] and [`adapt_uncacheable_context_fn`].
fn with_token_added(tk: &str, p: Parser) -> Parser {
    let tk: Arc<str> = Arc::from(tk);
    with_fn(
        move |g| {
            let tk = tk.clone();
            adapt_uncacheable_context_fn(
                move |core: &ParserContextCore| {
                    let mut core = core.clone();
                    core.tokens.insert(&tk);
                    core
                },
                g,
            )
        },
        p,
    )
}

/// A function on the cacheable context, as `adaptCacheableContext` takes it: the program's
/// `ctxPrec n`, `ctxForbid tk`, `ctxSaved n` (phase 3d; `tests/engine/lean.rs`, `PRELUDE_3D`).
/// No toolchain constant has that type, so a grammar cannot carry one; the cases pass the
/// engine's combinator ([`adapt_cacheable_context`]) a function of Rust.
type ContextMap = Box<dyn Fn(&CacheableParserContext) -> CacheableParserContext + Send + Sync>;

fn context_map(e: &Expr) -> Result<ContextMap, String> {
    let Expr::App(head, args) = e else {
        return Err(format!("not a context function: {e:?}"));
    };
    let (Expr::Ident(name), [arg]) = (&**head, args.as_slice()) else {
        return Err(format!("not a context function: {e:?}"));
    };
    match (name.as_str(), arg) {
        ("ctxPrec", Expr::Nat(n)) => {
            let prec = u32::try_from(*n).map_err(|e| e.to_string())?;
            Ok(Box::new(move |c: &CacheableParserContext| {
                CacheableParserContext { prec, ..c.clone() }
            }))
        }
        ("ctxForbid", Expr::Str(tk)) => {
            let tk = tk.clone();
            Ok(Box::new(move |c: &CacheableParserContext| {
                CacheableParserContext {
                    forbidden_tks: Arc::from(vec![Token::from(tk.as_str())]),
                    ..c.clone()
                }
            }))
        }
        ("ctxSaved", Expr::Nat(n)) => {
            let pos = usize::try_from(*n).map_err(|e| e.to_string())?;
            Ok(Box::new(move |c: &CacheableParserContext| {
                CacheableParserContext {
                    saved_pos: Some(BytePos::new(pos)),
                    ..c.clone()
                }
            }))
        }
        _ => Err(format!("not a context function: {e:?}")),
    }
}

fn ident(
    compiler: &EngineCompiler,
    x: &str,
    args: &[Value<Parser>],
) -> Result<Value<Parser>, String> {
    // A predicate of Lean's `Char` (`Char.isDigit`, …): a function value by its Lean name.
    if registry::lean_char_predicate(x).is_some() && args.is_empty() {
        return Ok(Value::NativeFn(Arc::from(x)));
    }
    // `Parser.eoi` (written so because `open Lean Parser Elab Command` makes `eoi` ambiguous).
    let full = match x.strip_prefix("Parser.") {
        Some(rest) => format!("Lean.Parser.{rest}"),
        None => format!("Lean.Parser.{x}"),
    };
    if (native_function(&full).is_some() || parser_fn_map_function(&full).is_some())
        && args.is_empty()
    {
        return Ok(Value::NativeFn(Arc::from(full.as_str())));
    }
    if let Some((_, arity)) = BUILTINS.iter().find(|(n, _)| *n == x) {
        if args.len() != *arity {
            return Err(format!("{x} takes {arity} arguments"));
        }
        return builtin(x, args);
    }
    // A component in `«»` is read as Lean reads it (`Command.«open»`).
    let name = Name::from_display(&full).map_err(|e| format!("{full}: {e:?}"))?;
    let value = compiler
        .eval_const(&name)
        .map_err(|e| format!("{full}: {e}"))?;
    if args.is_empty() {
        return Ok(value);
    }
    match value {
        Value::Fn(f) => f(args).map_err(|e| format!("{full}: {e}")),
        other => Err(format!("{full} is not a function: {other:?}")),
    }
}

/// The byte position of `⟨n⟩` values.
pub fn byte_pos(n: usize) -> BytePos {
    BytePos::new(n)
}
