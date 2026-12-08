//! The tables of a syntax category and the alias table (`TokenMap`, `PrattParsingTables`,
//! `ParserCategory`, `LeadingIdentBehavior`: `Lean/Parser/Types.lean`, `Lean/Parser/Basic.lean`;
//! `AliasValue`, `ParserAliasInfo`: `Lean/Parser/Extension.lean`).
//!
//! These are plain data. *How* entries get into them (the tiers builtin, imported, in-file and
//! `open … in`, the order inside a tier, activation of scoped entries: rule E25a) is the
//! business of [`crate::env`] and [`crate::module`]; *how they are searched* (indexing by the
//! first token, the identifier behaviours, longest match: E23-E25) is the business of
//! [`crate::engine`]. What is fixed here is the representation both sides agree on, and above
//! all the **order of the lists**, which is observable: candidates of a longest match that tie
//! become the children of a `choice` node in list order.

use super::{Parser, Prio};
use crate::name::Name;
use crate::parser::KindSet;
use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;

/// `Lean.Parser.TokenMap α`: a map from first tokens (as one-component names) to lists.
///
/// `insert` puts the new element at the **front** of the list of its key, as Lean's
/// `TokenMap.insert` (`v :: vs`). A list is therefore in reverse order of insertion: the entry
/// registered last comes first.
#[derive(Clone, Debug)]
pub struct TokenMap<T> {
    map: BTreeMap<Name, Vec<T>>,
}

impl<T> Default for TokenMap<T> {
    fn default() -> TokenMap<T> {
        TokenMap {
            map: BTreeMap::new(),
        }
    }
}

impl<T> TokenMap<T> {
    /// The empty map.
    pub fn new() -> TokenMap<T> {
        TokenMap::default()
    }

    /// `TokenMap.insert map k v`: `v` becomes the first element of the list of `k`.
    pub fn insert(&mut self, key: Name, value: T) {
        self.map.entry(key).or_default().insert(0, value);
    }

    /// The list of `key` to change in place (created empty when absent). A caller that leaves
    /// it empty removes the key with [`TokenMap::remove_if_empty`], so that the map equals one
    /// built by [`TokenMap::insert`] alone.
    pub fn list_mut(&mut self, key: Name) -> &mut Vec<T> {
        self.map.entry(key).or_default()
    }

    /// Removes `key` when its list is empty.
    pub fn remove_if_empty(&mut self, key: &Name) {
        if self.map.get(key).is_some_and(Vec::is_empty) {
            self.map.remove(key);
        }
    }

    /// The list of a key, newest entry first; empty when the key is absent.
    pub fn get(&self, key: &Name) -> &[T] {
        self.map.get(key).map_or(&[], Vec::as_slice)
    }

    /// `true` when the key has a list.
    pub fn contains_key(&self, key: &Name) -> bool {
        self.map.contains_key(key)
    }

    /// The keys with their lists, in the order of [`Name`].
    pub fn iter(&self) -> impl Iterator<Item = (&Name, &[T])> {
        self.map.iter().map(|(key, list)| (key, list.as_slice()))
    }

    /// The number of keys.
    pub fn len(&self) -> usize {
        self.map.len()
    }

    /// `true` when the map has no key.
    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }
}

/// One parser of a category table: Lean's pair `(Parser × Nat)` plus the name it was registered
/// under.
#[derive(Clone, Debug)]
pub struct TableEntry {
    /// The parser.
    pub parser: Parser,
    /// Its priority (`prio`): among the longest matches only those of the highest priority
    /// survive.
    pub prio: Prio,
    /// The declaration the entry was registered for. **Not in Lean's tables**; kept for traces,
    /// statistics and the comparison instruments, and never to be used for a parsing decision.
    pub decl_name: Name,
}

/// `Lean.Parser.PrattParsingTables`: the parsers of one category.
///
/// A parser whose first tokens are known is in the `…_table` under each of them; a parser whose
/// first tokens are unknown is in the `…_parsers` list and is tried at every position. All lists
/// are in Lean's list order, **newest entry first**.
#[derive(Clone, Debug, Default)]
pub struct PrattParsingTables {
    /// `leadingTable`.
    pub leading_table: TokenMap<TableEntry>,
    /// `leadingParsers`: leading parsers without known first token.
    pub leading_parsers: Vec<TableEntry>,
    /// `trailingTable`.
    pub trailing_table: TokenMap<TableEntry>,
    /// `trailingParsers`: trailing parsers without known first token (function application, …).
    pub trailing_parsers: Vec<TableEntry>,
}

/// `Lean.Parser.LeadingIdentBehavior`: what the category does when the next token is an
/// identifier that is also (the text of) a token.
///
/// In the grammar dump it is written `default`, `symbol`, `both`.
#[derive(
    Clone, Copy, PartialEq, Eq, Hash, Debug, Default, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "lowercase")]
pub enum LeadingIdentBehavior {
    /// `default`: an identifier is an identifier.
    #[default]
    Default,
    /// `symbol`: if the identifier's text is a first token of the category, it is treated as
    /// that token (the `tactic` category: `apply`, `exact`, … are not reserved words).
    Symbol,
    /// `both`: both readings are tried.
    Both,
}

/// `Lean.Parser.ParserCategory`: one syntax category (`term`, `command`, `tactic`, …).
#[derive(Clone, Debug, Default)]
pub struct ParserCategory {
    /// `declName`: the declaration that introduced the category (anonymous for some builtin
    /// ones).
    pub decl_name: Name,
    /// `kinds`: the node kinds of the parsers of the category.
    pub kinds: KindSet,
    /// `tables`.
    pub tables: PrattParsingTables,
    /// `behavior`.
    pub behavior: LeadingIdentBehavior,
}

/// A function from one parser to a parser (the value of a unary alias).
pub type UnaryAlias<P> = Arc<dyn Fn(&P) -> P + Send + Sync>;

/// A function from two parsers to a parser (the value of a binary alias).
pub type BinaryAlias<P> = Arc<dyn Fn(&P, &P) -> P + Send + Sync>;

/// `Lean.Parser.AliasValue α`: what a parser alias stands for. An alias is the short name under
/// which a parser or combinator can be used in `syntax` declarations (`ident`, `many`, `sepBy`,
/// `ppSpace`, …); the constructors `const`, `unary` and `binary` of a parser description refer
/// to aliases.
///
/// The type is generic in the parser type because a grammar can be interpreted in more than one
/// way ([`crate::grammar::ParserAlgebra`]); the engine uses `AliasValue<Parser>`.
#[derive(Clone)]
pub enum AliasValue<P> {
    /// `const p`: a parser.
    Const(P),
    /// `unary f`: a combinator with one argument.
    Unary(UnaryAlias<P>),
    /// `binary f`: a combinator with two arguments.
    Binary(BinaryAlias<P>),
}

impl<P> AliasValue<P> {
    /// The number of parser arguments: 0, 1 or 2.
    pub fn arity(&self) -> usize {
        match self {
            AliasValue::Const(_) => 0,
            AliasValue::Unary(_) => 1,
            AliasValue::Binary(_) => 2,
        }
    }
}

/// An alias with what Lean keeps about it in three tables (`parserAliasesRef`,
/// `parserAlias2kindRef`, `parserAliases2infoRef`).
#[derive(Clone)]
pub struct AliasEntry<P> {
    /// The value.
    pub value: AliasValue<P>,
    /// `ParserAliasInfo.declName`: the declaration behind the alias.
    pub decl_name: Name,
    /// The node kind the alias produces, if it was registered with one (`parserAlias2kindRef`).
    pub kind: Option<Name>,
    /// `ParserAliasInfo.stackSz?`: how many syntax nodes the alias pushes (`None`: not a fixed
    /// number). The `syntax` command uses it to decide where it must wrap arguments in a group.
    pub stack_sz: Option<usize>,
    /// `ParserAliasInfo.autoGroupArgs`: whether arguments that push other than one node are
    /// wrapped in a group automatically.
    pub auto_group_args: bool,
}

impl<P> fmt::Debug for AliasEntry<P> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AliasEntry")
            .field("decl_name", &self.decl_name)
            .field("arity", &self.value.arity())
            .field("kind", &self.kind)
            .field("stack_sz", &self.stack_sz)
            .field("auto_group_args", &self.auto_group_args)
            .finish()
    }
}
