//! **Filing**: where a parser goes in its category, as Lean's `addLeadingParser` and
//! `addTrailingParser` (`Lean/Parser/Extension.lean`) put it, and how a category looks a token up
//! (`indexed`, `Lean/Parser/Basic.lean`, which applies the category's
//! [`LeadingIdentBehavior`]).
//!
//! A parser whose first tokens are `tokens tks` or `optTokens tks` is inserted under each
//! **distinct** token of `tks` (`eraseDups`, each token as a one-component name), newest entry
//! first; any other parser goes to the front of the list of parsers tried at every token. Both
//! add the declaration name to the kinds of the category.

use crate::name::Name;
use crate::parser::{
    FirstTokens, LeadingIdentBehavior, Parser, ParserCategory, Prio, TableEntry, TokenMap,
};

/// Where a parser is filed in its table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Filing {
    /// Under each of these keys, in order (the first tokens without duplicates, as names).
    Indexed(Vec<Name>),
    /// In the list tried at every token.
    Unindexed,
}

/// The filing of a parser with these first tokens.
pub fn filing(first_tokens: &FirstTokens) -> Filing {
    match first_tokens.indexed_tokens() {
        Some(tokens) => {
            let mut keys: Vec<Name> = Vec::new();
            for token in tokens {
                let key = Name::mk_simple(token);
                if !keys.contains(&key) {
                    keys.push(key);
                }
            }
            Filing::Indexed(keys)
        }
        None => Filing::Unindexed,
    }
}

fn file_into(
    table: &mut TokenMap<TableEntry>,
    list: &mut Vec<TableEntry>,
    entry: TableEntry,
) -> Filing {
    let place = filing(&entry.parser.info.first_tokens);
    match &place {
        Filing::Indexed(keys) => {
            for key in keys {
                table.insert(key.clone(), entry.clone());
            }
        }
        Filing::Unindexed => list.insert(0, entry),
    }
    place
}

/// `addLeadingParser` / `addTrailingParser` on one category: files `parser` (registered for
/// `decl_name` with priority `prio`) and adds `decl_name` to the kinds. Returns where it went.
pub fn add_parser(
    category: &mut ParserCategory,
    leading: bool,
    decl_name: Name,
    parser: Parser,
    prio: Prio,
) -> Filing {
    category.kinds.insert(decl_name.clone());
    let entry = TableEntry {
        parser,
        prio,
        decl_name,
    };
    let tables = &mut category.tables;
    if leading {
        file_into(
            &mut tables.leading_table,
            &mut tables.leading_parsers,
            entry,
        )
    } else {
        file_into(
            &mut tables.trailing_table,
            &mut tables.trailing_parsers,
            entry,
        )
    }
}

/// The next token as `indexed` sees it (the result of `peekToken`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PeekedToken {
    /// An atom (a symbol or keyword).
    Atom(String),
    /// An identifier with its value.
    Ident(Name),
    /// A node of this kind (a literal: `num`, `str`, …).
    Node(Name),
    /// Anything else (missing, end of input): nothing is indexed.
    Other,
}

/// `indexed map c s behavior`: the entries of `map` tried at the token `peeked`, in Lean's
/// order. For an identifier the category's behaviour decides: `default` looks up `ident`;
/// `symbol` looks up the identifier's value first and `ident` if absent; `both` concatenates the
/// entries of the value and those of `ident` (once if they are the same key).
pub fn indexed<'a, T>(
    map: &'a TokenMap<T>,
    peeked: &PeekedToken,
    behavior: LeadingIdentBehavior,
) -> Vec<&'a T> {
    let ident = Name::mk_simple("ident");
    let find = |key: &Name| -> Vec<&'a T> { map.get(key).iter().collect() };
    match peeked {
        PeekedToken::Atom(sym) => find(&Name::mk_simple(sym)),
        PeekedToken::Ident(val) => match behavior {
            LeadingIdentBehavior::Default => find(&ident),
            LeadingIdentBehavior::Symbol => {
                if map.contains_key(val) {
                    find(val)
                } else {
                    find(&ident)
                }
            }
            LeadingIdentBehavior::Both => {
                if map.contains_key(val) {
                    let mut entries = find(val);
                    if *val != ident {
                        entries.extend(find(&ident));
                    }
                    entries
                } else {
                    find(&ident)
                }
            }
        },
        PeekedToken::Node(kind) => find(kind),
        PeekedToken::Other => Vec::new(),
    }
}
