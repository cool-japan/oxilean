//! The reader of `laws.txt`, the text that holds the kernel's own functions on
//! natural numbers and the proofs that a declared operation agrees with them.
//!
//! The language is stated at the top of that file. A name that begins with
//! `%` is one of the text's own and becomes a constant under
//! [`own_name`]; every other name that is not bound is the name of a constant
//! of the environment under judgement, compared by its components.

use crate::{BinderInfo, Expr, Level, Name, Node};
use std::collections::HashMap;

/// The text itself.
const TEXT: &str = include_str!("laws.txt");

/// The first component of every name the text declares. No environment is
/// asked about it: a file that uses it takes itself out of the judgement,
/// because the judged environment then declares the name twice.
const OWN: &str = "literal operation";

/// The name of the text's constant `%leaf`.
pub(super) fn own_name(leaf: &str) -> Name {
    Name::str(OWN).append_str(leaf)
}

/// One word or sign of the text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Token<'t> {
    Word(&'t str),
    Lambda,
    Pi,
    Arrow,
    Comma,
    Colon,
    Is,
    End,
    Or,
    Open,
    Close,
    OpenLevels,
    CloseLevels,
}

/// What an item of the text declares.
pub(super) enum Item {
    /// `def`: a definition, trusted for what it says when it is one of the
    /// kernel's functions, and checked like any other.
    Definition {
        /// Its type.
        ty: Expr,
        /// Its value.
        value: Expr,
    },
    /// `thm`: a theorem with the candidates for its proof, in order.
    Theorem {
        /// The proposition.
        ty: Expr,
        /// The candidates.
        proofs: Vec<Expr>,
    },
    /// `take`: an argument of an application inside a constant of the file.
    Argument {
        /// Which argument, from 0.
        index: usize,
        /// The constant that is applied.
        of: Name,
        /// The constant whose value is the application.
        within: Name,
        /// Below how many leading binders of that value.
        under: usize,
    },
}

/// An item and the items of the text it names, in the order of the text.
pub(super) struct Parsed {
    pub(super) item: Item,
    pub(super) uses: Vec<&'static str>,
}

/// The text, cut into items; an item is read when it is asked for.
pub(super) struct Laws {
    tokens: Vec<Token<'static>>,
    /// For each item its position in the text and its tokens: from the word
    /// that opens it up to its `;`, which is left out.
    items: HashMap<&'static str, (usize, std::ops::Range<usize>)>,
}

impl Laws {
    /// Cut the text into its items.
    pub(super) fn read() -> Result<Self, String> {
        let tokens = tokens(TEXT)?;
        let mut items = HashMap::new();
        let mut start = 0;
        for (at, token) in tokens.iter().enumerate() {
            if *token != Token::End {
                continue;
            }
            let name = match tokens.get(start..start + 2) {
                Some([Token::Word("def" | "thm" | "take"), Token::Word(name)]) => name,
                _ => return Err(format!("item {}: no declaration", items.len())),
            };
            let leaf = name
                .strip_prefix('%')
                .ok_or_else(|| format!("{name}: not a name of the text"))?;
            let order = items.len();
            if items.insert(leaf, (order, start..at)).is_some() {
                return Err(format!("{name}: declared twice"));
            }
            start = at + 1;
        }
        if start != tokens.len() {
            return Err("the last item has no end".to_string());
        }
        Ok(Self { tokens, items })
    }

    /// Read the item `leaf`. It names earlier items only.
    pub(super) fn item(&self, leaf: &str) -> Result<Parsed, String> {
        let (order, range) = self
            .items
            .get(leaf)
            .ok_or_else(|| format!("%{leaf}: not declared"))?;
        let mut reader = Reader {
            laws: self,
            order: *order,
            tokens: &self.tokens[range.clone()],
            at: 2,
            scope: Vec::new(),
            uses: Vec::new(),
        };
        let item = match reader.tokens.first() {
            Some(Token::Word("take")) => reader.argument()?,
            Some(Token::Word("def")) => {
                reader.expect(Token::Colon)?;
                let ty = reader.term()?;
                reader.expect(Token::Is)?;
                let value = reader.term()?;
                Item::Definition { ty, value }
            }
            _ => {
                reader.expect(Token::Colon)?;
                let ty = reader.term()?;
                reader.expect(Token::Is)?;
                let mut proofs = vec![reader.term()?];
                while reader.peek() == Some(Token::Or) {
                    reader.at += 1;
                    proofs.push(reader.term()?);
                }
                Item::Theorem { ty, proofs }
            }
        };
        if let Some(extra) = reader.peek() {
            return Err(format!("%{leaf}: {extra:?} after its end"));
        }
        let mut uses = reader.uses;
        uses.sort_unstable();
        uses.dedup();
        Ok(Parsed {
            item,
            uses: uses.into_iter().map(|(_, name)| name).collect(),
        })
    }

    /// The names of all items, in the order of the text.
    #[cfg(test)]
    pub(super) fn names(&self) -> Vec<&'static str> {
        let mut names: Vec<(usize, &'static str)> = self
            .items
            .iter()
            .map(|(name, (at, _))| (*at, *name))
            .collect();
        names.sort_unstable();
        names.into_iter().map(|(_, name)| name).collect()
    }
}

/// Whether `c` may stand in a word.
fn in_word(c: char) -> bool {
    c.is_alphanumeric() && c != 'λ' && c != 'Π' || matches!(c, '_' | '\'' | '%')
}

/// Cut `text` into words and signs.
fn tokens(text: &'static str) -> Result<Vec<Token<'static>>, String> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let after = &rest[c.len_utf8()..];
        let (token, tail) = match c {
            _ if c.is_whitespace() => {
                rest = after;
                continue;
            }
            '-' if after.starts_with('-') => {
                rest = after.find('\n').map_or("", |end| &after[end..]);
                continue;
            }
            'λ' => (Token::Lambda, after),
            'Π' => (Token::Pi, after),
            '→' => (Token::Arrow, after),
            ',' => (Token::Comma, after),
            ';' => (Token::End, after),
            '|' => (Token::Or, after),
            '(' => (Token::Open, after),
            ')' => (Token::Close, after),
            '}' => (Token::CloseLevels, after),
            ':' => match after.strip_prefix('=') {
                Some(tail) => (Token::Is, tail),
                None => (Token::Colon, after),
            },
            '.' => match after.strip_prefix('{') {
                Some(tail) => (Token::OpenLevels, tail),
                None => return Err("a dot outside a name".to_string()),
            },
            _ if in_word(c) => {
                let mut end = 0;
                let mut chars = rest.char_indices().peekable();
                while let Some((at, c)) = chars.next() {
                    let next_in_word = chars.peek().is_some_and(|(_, next)| in_word(*next));
                    if !(in_word(c) || c == '.' && next_in_word) {
                        break;
                    }
                    end = at + c.len_utf8();
                }
                (Token::Word(&rest[..end]), &rest[end..])
            }
            _ => return Err(format!("the sign {c:?}")),
        };
        out.push(token);
        rest = tail;
    }
    Ok(out)
}

/// The reader of one item.
struct Reader<'l> {
    laws: &'l Laws,
    order: usize,
    tokens: &'l [Token<'static>],
    at: usize,
    /// The bound variables, the innermost last; an arrow binds none (`""`).
    scope: Vec<&'static str>,
    uses: Vec<(usize, &'static str)>,
}

impl Reader<'_> {
    fn peek(&self) -> Option<Token<'static>> {
        self.tokens.get(self.at).copied()
    }

    fn next(&mut self) -> Result<Token<'static>, String> {
        let token = self.peek().ok_or("the item ends too early")?;
        self.at += 1;
        Ok(token)
    }

    fn expect(&mut self, wanted: Token<'static>) -> Result<(), String> {
        let got = self.next()?;
        if got == wanted {
            Ok(())
        } else {
            Err(format!("{wanted:?} expected, {got:?} at {}", self.at))
        }
    }

    fn word(&mut self) -> Result<&'static str, String> {
        match self.next()? {
            Token::Word(word) => Ok(word),
            other => Err(format!("a word expected, {other:?} at {}", self.at)),
        }
    }

    fn number(&mut self) -> Result<usize, String> {
        let word = self.word()?;
        word.parse().map_err(|_| format!("{word}: not a number"))
    }

    /// `:= i of H in C under k`
    fn argument(&mut self) -> Result<Item, String> {
        self.expect(Token::Is)?;
        let index = self.number()?;
        self.expect(Token::Word("of"))?;
        let of = Name::from_str(self.word()?);
        self.expect(Token::Word("in"))?;
        let within = Name::from_str(self.word()?);
        self.expect(Token::Word("under"))?;
        let under = self.number()?;
        Ok(Item::Argument {
            index,
            of,
            within,
            under,
        })
    }

    /// A binder with its body, an arrow, or an application.
    fn term(&mut self) -> Result<Expr, String> {
        match self.peek() {
            Some(Token::Lambda) => return self.binders(Expr::Lam),
            Some(Token::Pi) => return self.binders(Expr::Pi),
            _ => {}
        }
        let from = self.application()?;
        if self.peek() != Some(Token::Arrow) {
            return Ok(from);
        }
        self.at += 1;
        self.scope.push("");
        let to = self.term()?;
        self.scope.pop();
        Ok(Expr::Pi(
            BinderInfo::Default,
            Name::str("a"),
            Node::new(from),
            Node::new(to),
        ))
    }

    /// `λ (x y : T) (z : U), body`, or the same with `Π`.
    fn binders(&mut self, make: fn(BinderInfo, Name, Node, Node) -> Expr) -> Result<Expr, String> {
        self.at += 1;
        let outside = self.scope.len();
        let mut bound: Vec<(&'static str, Expr)> = Vec::new();
        while self.peek() == Some(Token::Open) {
            self.at += 1;
            let mut names = Vec::new();
            while let Some(Token::Word(name)) = self.peek() {
                names.push(name);
                self.at += 1;
            }
            self.expect(Token::Colon)?;
            let start = self.at;
            for name in names {
                // Read once for each name: under the name before it the type
                // is one binder deeper.
                self.at = start;
                let ty = self.term()?;
                bound.push((name, ty));
                self.scope.push(name);
            }
            self.expect(Token::Close)?;
        }
        self.expect(Token::Comma)?;
        let mut body = self.term()?;
        self.scope.truncate(outside);
        for (name, ty) in bound.into_iter().rev() {
            body = make(
                BinderInfo::Default,
                Name::str(name),
                Node::new(ty),
                Node::new(body),
            );
        }
        Ok(body)
    }

    fn application(&mut self) -> Result<Expr, String> {
        let mut term = self.atom()?;
        while matches!(self.peek(), Some(Token::Word(_) | Token::Open)) {
            let argument = self.atom()?;
            term = Expr::App(Node::new(term), Node::new(argument));
        }
        Ok(term)
    }

    fn atom(&mut self) -> Result<Expr, String> {
        let word = match self.next()? {
            Token::Open => {
                let term = self.term()?;
                self.expect(Token::Close)?;
                return Ok(term);
            }
            Token::Word(word) => word,
            other => return Err(format!("a term expected, {other:?} at {}", self.at)),
        };
        if let Some(depth) = self.scope.iter().rev().position(|bound| *bound == word) {
            let index = u32::try_from(depth).map_err(|e| e.to_string())?;
            return Ok(Expr::BVar(index));
        }
        match word {
            "Prop" => return Ok(Expr::Sort(Level::zero())),
            "Type" => return Ok(Expr::Sort(Level::succ(Level::zero()))),
            _ => {}
        }
        if let Some(leaf) = word.strip_prefix('%') {
            match self.laws.items.get(leaf) {
                Some((order, _)) if *order < self.order => self.uses.push((*order, leaf)),
                _ => return Err(format!("{word}: not declared before its use")),
            }
            return Ok(Expr::Const(own_name(leaf), Vec::new()));
        }
        let mut levels = Vec::new();
        if self.peek() == Some(Token::OpenLevels) {
            loop {
                self.at += 1;
                let mut level = Level::zero();
                for _ in 0..self.number()? {
                    level = Level::succ(level);
                }
                levels.push(level);
                if self.peek() != Some(Token::Comma) {
                    break;
                }
            }
            self.expect(Token::CloseLevels)?;
        }
        Ok(Expr::Const(Name::from_str(word), levels))
    }
}
