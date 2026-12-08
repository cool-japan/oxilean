//! **The case language** of the engine oracles: a small subset of Lean's term syntax that is
//! valid Lean as it is written (the Lean file of the fixture contains the case texts verbatim)
//! and that this module evaluates **through the engine algebra**.
//!
//! Grammar: an application `f a b …` of atoms; an atom is `( … )`, a string `"…"`, a character
//! `'c'`, a natural number, `⟨n⟩` (a `String.Pos.Raw`), a name literal `` `a.b ``, `true`,
//! `false`, a list `["a", "b"]` or `#["a", "b"]` of strings, or an identifier.
//!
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
use oxilean_syntax::parser::{
    adapt_uncacheable_context_fn, CacheableParserContext, Parser, ParserContextCore, ParserFn,
};
use oxilean_syntax::syntax::BytePos;
use oxilean_syntax::token::basic::{
    ch_fn, raw_fn, satisfy_fn, str_aux, take_until_fn, take_while1_fn, take_while_fn,
};
use oxilean_syntax::token::classes::is_whitespace;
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
    /// A natural number.
    Nat(u64),
    /// `⟨n⟩`.
    Pos(usize),
    /// `` `a.b ``.
    Name(String),
    /// `true` / `false`.
    Bool(bool),
    /// `["a", …]` / `#["a", …]`.
    Strs(Vec<String>),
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
                    out.push(match c {
                        'n' => '\n',
                        't' => '\t',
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
        c.is_whitespace() || matches!(c, '(' | ')' | '[' | ']' | ',' | '⟩')
    }

    fn word(&mut self) -> String {
        let start = self.i;
        while self.peek().is_some_and(|c| !Self::atom_end(c)) {
            self.i += 1;
        }
        self.chars[start..self.i].iter().collect()
    }

    fn atom(&mut self) -> Result<Option<Expr>, String> {
        self.skip_ws();
        let Some(c) = self.peek() else {
            return Ok(None);
        };
        Ok(Some(match c {
            ')' | ']' | ',' => return Ok(None),
            '(' => {
                self.i += 1;
                let e = self.app()?;
                self.expect(')')?;
                e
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
                        other => other,
                    };
                }
                self.expect('\'')?;
                Expr::Char(c)
            }
            '⟨' => {
                self.i += 1;
                let n = self.word();
                self.expect('⟩')?;
                Expr::Pos(n.parse().map_err(|e| self.fail(&format!("{e}")))?)
            }
            '`' => {
                self.i += 1;
                Expr::Name(self.word())
            }
            '[' | '#' => {
                if c == '#' {
                    self.i += 1;
                }
                self.expect('[')?;
                let mut items = Vec::new();
                loop {
                    self.skip_ws();
                    if self.peek() == Some(']') {
                        self.i += 1;
                        break;
                    }
                    items.push(self.string()?);
                    self.skip_ws();
                    if self.peek() == Some(',') {
                        self.i += 1;
                    }
                }
                Expr::Strs(items)
            }
            d if d.is_ascii_digit() => {
                let w = self.word();
                Expr::Nat(w.parse().map_err(|e| self.fail(&format!("{e}")))?)
            }
            _ => match self.word().as_str() {
                "" => return Err(self.fail("unexpected character")),
                "true" => Expr::Bool(true),
                "false" => Expr::Bool(false),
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
        Ok(if args.is_empty() {
            head
        } else {
            Expr::App(Box::new(head), args)
        })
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

/// The character predicates a case may name.
const CHAR_PREDICATES: &[&str] = &["Char.isDigit", "Char.isAlpha", "Char.isWhitespace"];

fn char_predicate(v: &Value<Parser>) -> Result<fn(char) -> bool, String> {
    match v {
        Value::NativeFn(id) => match &**id {
            "Char.isDigit" => Ok(|c: char| c.is_ascii_digit()),
            "Char.isAlpha" => Ok(|c: char| c.is_ascii_alphabetic()),
            "Char.isWhitespace" => Ok(is_whitespace),
            other => Err(format!("no character predicate {other}")),
        },
        other => Err(format!("expected a character predicate, found {other:?}")),
    }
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
            Arc::new(move |c, s| satisfy_fn(p, &msg, c, s))
        }
        "takeWhileFn" => {
            let p = char_predicate(&args[0])?;
            Arc::new(move |c, s| take_while_fn(p, c, s))
        }
        "takeWhile1Fn" => {
            let (p, msg) = (char_predicate(&args[0])?, as_str(&args[1])?);
            Arc::new(move |c, s| take_while1_fn(p, &msg, c, s))
        }
        "takeUntilFn" => {
            let p = char_predicate(&args[0])?;
            Arc::new(move |c, s| take_until_fn(p, c, s))
        }
        other => return Err(format!("no builtin {other}")),
    };
    Ok(Value::Parser(Parser::from_fn(move |c, s| f(c, s))))
}

/// Evaluates a case expression with `compiler`.
pub fn eval(compiler: &EngineCompiler, e: &Expr) -> Result<Value<Parser>, String> {
    match e {
        Expr::Str(s) => Ok(Value::Str(Arc::from(s.as_str()))),
        Expr::Char(c) => Ok(Value::Char(*c)),
        Expr::Nat(n) => Ok(Value::Nat(*n)),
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
        Expr::App(head, args) if **head == Expr::Ident("adaptCacheableContext".to_owned()) => {
            let [f, p] = args.as_slice() else {
                return Err("adaptCacheableContext takes 2 arguments".to_owned());
            };
            let p = eval(compiler, p)?
                .into_parser()
                .map_err(|e| format!("adaptCacheableContext: {e}"))?;
            Ok(Value::Parser(adapt_cacheable_context(context_map(f)?, p)))
        }
        Expr::App(head, args) if **head == Expr::Ident("withTokenAdded".to_owned()) => {
            let [Expr::Str(tk), p] = args.as_slice() else {
                return Err("withTokenAdded takes a string and a parser".to_owned());
            };
            let p = eval(compiler, p)?
                .into_parser()
                .map_err(|e| format!("withTokenAdded: {e}"))?;
            Ok(Value::Parser(with_token_added(tk, p)))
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
    if CHAR_PREDICATES.contains(&x) && args.is_empty() {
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
