//! **The ordered state of the parser extension**: which parsers are active, in Lean's order.
//!
//! Lean's `ParserExtension.State` is the result of a sequence of `addEntry` calls on persistent
//! values: every `addParser` conses the parser onto the front of its list, so a table list is in
//! reverse order of insertion; the only way an entry leaves the state is the restoration of an
//! older state when a scope ends. The state is therefore fully described by its **set of active
//! entries, each with the time it was inserted** ([`EntryTier`]): sorting the entries by that
//! time and filing them one after the other reproduces every table list (removing entries keeps
//! the relative order of the rest, as a scope pop does).
//!
//! [`OrderedState`] is that description. It keeps, besides the entries, what the parser reads
//! from the state: the token table (the union of the tokens of the active parsers, counted, so
//! that entries can leave), the node kinds, and the categories.
//!
//! The tables of the categories and the token table are kept **incrementally**: an insertion
//! files the entry at the place its time gives it in each list (lists are newest first, so the
//! place is before the first entry inserted earlier), a removal takes it out, and a token enters
//! or leaves the token table when its count changes between 0 and 1. Every category is behind
//! its own [`Arc`] and the token table is persistent, so a clone (a snapshot) costs a few
//! reference counts and a change copies only the category and the trie path it touches.
//! [`OrderedState::build_tables`], [`OrderedState::build_token_table`],
//! [`OrderedState::build_token_counts`] and [`OrderedState::build_kind_counts`] build the same
//! values from scratch **from the active entries themselves** (their information, filed oldest
//! first), never from the incremental counts, for the instruments that check the incremental
//! ones (W9 instrument, I2: a comparison with a table rebuilt from the same counts would not see
//! a count that was not decremented).

use super::EntryTier;
use crate::grammar::{add_parser, filing, Filing};
use crate::name::Name;
use crate::parser::{LeadingIdentBehavior, Parser, ParserCategory, Prio, TableEntry};
use crate::syntax::SyntaxNodeKind;
use crate::token::TokenTable;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

/// One active parser of a category: Lean's table entry with the declaration it was registered
/// for.
#[derive(Clone, Debug)]
pub struct ActiveParser {
    /// The category.
    pub cat: Name,
    /// The declaration registered (the key of the entry together with `cat`).
    pub decl: Name,
    /// Leading (`true`) or trailing.
    pub leading: bool,
    /// Its priority.
    pub prio: Prio,
    /// The parser; its information decides the filing and gives the tokens and kinds.
    pub parser: Parser,
}

/// A syntax category of the state: what `addParserCategory` stores besides the tables.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CategoryDecl {
    /// `declName`.
    pub decl_name: Name,
    /// `behavior`.
    pub behavior: LeadingIdentBehavior,
}

/// The (category, declaration) key of an entry.
pub type EntryKey = (Name, Name);

/// Why an entry could not be added or removed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StateError {
    /// The key is already active (Lean would add it a second time; the state model of this
    /// crate keeps one entry per key, as gold's sets do).
    AlreadyActive(EntryKey),
    /// The key is not active.
    NotActive(EntryKey),
    /// The category of the entry is not a category of the state.
    UnknownCategory(EntryKey),
}

impl std::fmt::Display for StateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StateError::AlreadyActive((c, d)) => write!(f, "{c}:{d} is already active"),
            StateError::NotActive((c, d)) => write!(f, "{c}:{d} is not active"),
            StateError::UnknownCategory((c, d)) => write!(f, "{c}:{d}: no category {c}"),
        }
    }
}

impl std::error::Error for StateError {}

/// Why [`OrderedState::retier`] re-stamped nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RetierError {
    /// The new times give this entry none.
    NoTime(EntryKey),
    /// The new times put this entry before (or at) the one that precedes it now.
    OrderChanged(EntryKey),
}

impl std::fmt::Display for RetierError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RetierError::NoTime((c, d)) => write!(f, "{c}:{d} gets no time"),
            RetierError::OrderChanged((c, d)) => write!(f, "{c}:{d} would change places"),
        }
    }
}

impl std::error::Error for RetierError {}

/// A planted defect of the ordered state (the feature `instrument-faults` only, off by
/// default): the instruments that check the incremental tables must catch it.
#[cfg(feature = "instrument-faults")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum StateFault {
    /// FAULT (W8 leftovers check, F2): removing an entry does not decrement the counts of its
    /// tokens, so a token whose last parser left stays in the token table.
    NoDecrement,
}

/// The ordered state of the parser extension (see the [module documentation](self)).
#[derive(Clone, Debug, Default)]
pub struct OrderedState {
    entries: Arc<BTreeMap<(EntryTier, Name, Name), Arc<ActiveParser>>>,
    stamps: Arc<HashMap<EntryKey, EntryTier>>,
    token_counts: Arc<BTreeMap<String, u32>>,
    kind_counts: Arc<HashMap<SyntaxNodeKind, u32>>,
    categories: Arc<BTreeMap<Name, CategoryDecl>>,
    active_scopes: Arc<BTreeSet<Name>>,
    tables: Arc<BTreeMap<Name, Arc<ParserCategory>>>,
    token_table: TokenTable,
    #[cfg(feature = "instrument-faults")]
    fault: Option<StateFault>,
}

impl OrderedState {
    /// The state with nothing registered.
    pub fn new() -> OrderedState {
        OrderedState::default()
    }

    /// The state with a planted fault ([`StateFault`]; instruments' fault tests only).
    #[cfg(feature = "instrument-faults")]
    pub fn with_fault(mut self, fault: StateFault) -> OrderedState {
        self.fault = Some(fault);
        self
    }

    /// Adds a category (`addParserCategory`). Adding one that exists replaces its declaration
    /// and behaviour and keeps its parsers; a new one gets the active entries of its name.
    pub fn add_category(&mut self, name: Name, decl: CategoryDecl) {
        let tables = Arc::make_mut(&mut self.tables);
        match tables.get_mut(&name) {
            Some(category) => {
                let category = Arc::make_mut(category);
                category.decl_name = decl.decl_name.clone();
                category.behavior = decl.behavior;
            }
            None => {
                let mut category = empty_category(&decl);
                for entry in self.entries.values().filter(|e| e.cat == name) {
                    file(&mut category, entry);
                }
                tables.insert(name.clone(), Arc::new(category));
            }
        }
        Arc::make_mut(&mut self.categories).insert(name, decl);
    }

    /// Removes a category; its active parsers stay in the state but are filed nowhere until it
    /// is added again.
    pub fn remove_category(&mut self, name: &Name) -> bool {
        let removed = Arc::make_mut(&mut self.categories).remove(name).is_some();
        if removed {
            Arc::make_mut(&mut self.tables).remove(name);
        }
        removed
    }

    /// The categories with their declarations, in the order of [`Name`].
    pub fn categories(&self) -> &BTreeMap<Name, CategoryDecl> {
        &self.categories
    }

    /// Inserts an entry at time `tier`. Its tokens enter the token table, its kinds the kind
    /// set.
    pub fn insert(&mut self, tier: EntryTier, entry: ActiveParser) -> Result<(), StateError> {
        let key = (entry.cat.clone(), entry.decl.clone());
        if self.stamps.contains_key(&key) {
            return Err(StateError::AlreadyActive(key));
        }
        let counts = Arc::make_mut(&mut self.token_counts);
        for token in entry.parser.info.tokens() {
            let n = counts.entry(token.to_string()).or_insert(0);
            *n += 1;
            if *n == 1 {
                self.token_table.insert(&token);
            }
        }
        let kinds = Arc::make_mut(&mut self.kind_counts);
        for kind in entry.parser.info.kinds() {
            *kinds.entry(kind).or_insert(0) += 1;
        }
        *kinds.entry(entry.decl.clone()).or_insert(0) += 1;
        if let Some(category) = Arc::make_mut(&mut self.tables).get_mut(&entry.cat) {
            let stamps = &self.stamps;
            let older = |e: &TableEntry| {
                stamps
                    .get(&(key.0.clone(), e.decl_name.clone()))
                    .is_some_and(|t| (*t, &e.decl_name) < (tier, &key.1))
            };
            file_before(Arc::make_mut(category), &entry, &older);
        }
        Arc::make_mut(&mut self.stamps).insert(key.clone(), tier);
        Arc::make_mut(&mut self.entries).insert((tier, key.0, key.1), Arc::new(entry));
        Ok(())
    }

    /// Removes the entry of `key` (what the end of a scope does to the entries added in it).
    pub fn remove(&mut self, cat: &Name, decl: &Name) -> Result<Arc<ActiveParser>, StateError> {
        let key = (cat.clone(), decl.clone());
        let tier = Arc::make_mut(&mut self.stamps)
            .remove(&key)
            .ok_or_else(|| StateError::NotActive(key.clone()))?;
        let entry = Arc::make_mut(&mut self.entries)
            .remove(&(tier, key.0.clone(), key.1.clone()))
            .ok_or(StateError::NotActive(key))?;
        #[cfg(feature = "instrument-faults")]
        let decrement = self.fault != Some(StateFault::NoDecrement);
        #[cfg(not(feature = "instrument-faults"))]
        let decrement = true;
        let counts = Arc::make_mut(&mut self.token_counts);
        for token in entry.parser.info.tokens() {
            if decrement && decrement_token(counts, token.as_ref()) {
                self.token_table.remove(&token);
            }
        }
        let kinds = Arc::make_mut(&mut self.kind_counts);
        for kind in entry.parser.info.kinds() {
            decrement_kind(kinds, &kind);
        }
        decrement_kind(kinds, &entry.decl);
        if let Some(category) = Arc::make_mut(&mut self.tables).get_mut(&entry.cat) {
            unfile(Arc::make_mut(category), &entry);
        }
        Ok(entry)
    }

    /// The same state with every active entry stamped with the time `tier_of` gives it, when
    /// that keeps the order of the entries (by time, then category and declaration, the order
    /// that files them): the tables, the token table, the kinds and the categories depend on
    /// that order only, so they are shared, not rebuilt. An entry `tier_of` gives no time, or a
    /// change of the order, is an error and nothing is re-stamped. (W9 instrument, I5: a header
    /// state built once serves every file whose header gives the same entries in the same order
    /// at other absolute times; no Lean function corresponds, Lean builds each file's state by
    /// importing.)
    pub fn retier(
        &self,
        tier_of: &dyn Fn(&ActiveParser) -> Option<EntryTier>,
    ) -> Result<OrderedState, RetierError> {
        let mut entries = BTreeMap::new();
        let mut stamps = HashMap::with_capacity(self.stamps.len());
        let mut previous: Option<(EntryTier, &Name, &Name)> = None;
        for ((_, cat, decl), entry) in self.entries.iter() {
            let tier =
                tier_of(entry).ok_or_else(|| RetierError::NoTime((cat.clone(), decl.clone())))?;
            if let Some(before) = previous {
                if before >= (tier, cat, decl) {
                    return Err(RetierError::OrderChanged((cat.clone(), decl.clone())));
                }
            }
            previous = Some((tier, cat, decl));
            stamps.insert((cat.clone(), decl.clone()), tier);
            entries.insert((tier, cat.clone(), decl.clone()), entry.clone());
        }
        let mut out = self.clone();
        out.entries = Arc::new(entries);
        out.stamps = Arc::new(stamps);
        Ok(out)
    }

    /// The time an active entry was inserted.
    pub fn tier_of(&self, cat: &Name, decl: &Name) -> Option<EntryTier> {
        self.stamps.get(&(cat.clone(), decl.clone())).copied()
    }

    /// `true` when the entry `(cat, decl)` is active.
    pub fn contains(&self, cat: &Name, decl: &Name) -> bool {
        self.stamps.contains_key(&(cat.clone(), decl.clone()))
    }

    /// The active entries, oldest first.
    pub fn entries(&self) -> impl Iterator<Item = (EntryTier, &ActiveParser)> {
        self.entries.iter().map(|((tier, _, _), e)| (*tier, &**e))
    }

    /// The number of active entries.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// `true` when no entry is active.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The tokens of the token table, each with the number of active parsers that mention it.
    pub fn token_counts(&self) -> &BTreeMap<String, u32> {
        &self.token_counts
    }

    /// The token table (`tokens` of the parser extension state).
    pub fn token_table(&self) -> TokenTable {
        self.token_table.clone()
    }

    /// The token table built from scratch from the information of the active entries
    /// (`addParserTokens` of each, oldest first): what [`OrderedState::token_table`] must equal.
    pub fn build_token_table(&self) -> TokenTable {
        self.build_token_counts()
            .keys()
            .map(String::as_str)
            .collect()
    }

    /// The token counts built from scratch from the information of the active entries: for
    /// each token, the number of active entries whose collected tokens hold it (an entry counts
    /// a token as often as its information lists it, as [`OrderedState::insert`] does). What
    /// [`OrderedState::token_counts`] must equal.
    pub fn build_token_counts(&self) -> BTreeMap<String, u32> {
        let mut counts: BTreeMap<String, u32> = BTreeMap::new();
        for entry in self.entries.values() {
            for token in entry.parser.info.tokens() {
                *counts.entry(token.to_string()).or_insert(0) += 1;
            }
        }
        counts
    }

    /// `true` when `kind` is a node kind of an active parser (or the declaration of one).
    pub fn has_kind(&self, kind: &SyntaxNodeKind) -> bool {
        self.kind_counts.contains_key(kind)
    }

    /// The node kinds of the active parsers and their declarations, each with the number of
    /// active entries that give it.
    pub fn kind_counts(&self) -> &HashMap<SyntaxNodeKind, u32> {
        &self.kind_counts
    }

    /// The kind counts built from scratch from the information of the active entries (their
    /// collected kinds and their declarations): what [`OrderedState::kind_counts`] must equal.
    pub fn build_kind_counts(&self) -> HashMap<SyntaxNodeKind, u32> {
        let mut kinds: HashMap<SyntaxNodeKind, u32> = HashMap::new();
        for entry in self.entries.values() {
            for kind in entry.parser.info.kinds() {
                *kinds.entry(kind).or_insert(0) += 1;
            }
            *kinds.entry(entry.decl.clone()).or_insert(0) += 1;
        }
        kinds
    }

    /// The namespaces whose scoped entries were activated in this state (`activeScopes`).
    pub fn active_scopes(&self) -> &BTreeSet<Name> {
        &self.active_scopes
    }

    /// Marks `ns` as activated; `false` when it already was.
    pub fn mark_active(&mut self, ns: Name) -> bool {
        Arc::make_mut(&mut self.active_scopes).insert(ns)
    }

    /// Replaces the set of activated namespaces.
    pub fn set_active_scopes(&mut self, scopes: BTreeSet<Name>) {
        self.active_scopes = Arc::new(scopes);
    }

    /// The categories with their tables: every list newest first as in Lean (kept
    /// incrementally, see the [module documentation](self)).
    pub fn tables(&self) -> &BTreeMap<Name, Arc<ParserCategory>> {
        &self.tables
    }

    /// The tables built from scratch by filing the active entries oldest first
    /// (`addLeadingParser` / `addTrailingParser`): what [`OrderedState::tables`] must equal.
    pub fn build_tables(&self) -> BTreeMap<Name, ParserCategory> {
        let mut out: BTreeMap<Name, ParserCategory> = self
            .categories
            .iter()
            .map(|(name, decl)| (name.clone(), empty_category(decl)))
            .collect();
        for entry in self.entries.values() {
            if let Some(category) = out.get_mut(&entry.cat) {
                file(category, entry);
            }
        }
        out
    }

    /// The entries whose category is not a category of the state (filed nowhere).
    pub fn orphans(&self) -> Vec<EntryKey> {
        self.entries
            .values()
            .filter(|e| !self.categories.contains_key(&e.cat))
            .map(|e| (e.cat.clone(), e.decl.clone()))
            .collect()
    }
}

/// A category of `decl` without parsers.
fn empty_category(decl: &CategoryDecl) -> ParserCategory {
    ParserCategory {
        decl_name: decl.decl_name.clone(),
        behavior: decl.behavior,
        ..ParserCategory::default()
    }
}

/// `addLeadingParser` / `addTrailingParser`: the entry at the front of its lists.
fn file(category: &mut ParserCategory, entry: &ActiveParser) {
    add_parser(
        category,
        entry.leading,
        entry.decl.clone(),
        entry.parser.clone(),
        entry.prio,
    );
}

/// Files `entry` in each of its lists before the first entry for which `older` holds (at the
/// end when there is none): the place filing every entry oldest first would give it.
fn file_before(
    category: &mut ParserCategory,
    entry: &ActiveParser,
    older: &dyn Fn(&TableEntry) -> bool,
) {
    category.kinds.insert(entry.decl.clone());
    let new = TableEntry {
        parser: entry.parser.clone(),
        prio: entry.prio,
        decl_name: entry.decl.clone(),
    };
    let tables = &mut category.tables;
    let (table, list) = if entry.leading {
        (&mut tables.leading_table, &mut tables.leading_parsers)
    } else {
        (&mut tables.trailing_table, &mut tables.trailing_parsers)
    };
    let insert = |list: &mut Vec<TableEntry>| {
        let at = list.iter().position(older).unwrap_or(list.len());
        list.insert(at, new.clone());
    };
    match filing(&entry.parser.info.first_tokens) {
        Filing::Indexed(keys) => {
            for key in keys {
                insert(table.list_mut(key));
            }
        }
        Filing::Unindexed => insert(list),
    }
}

/// Takes `entry` out of the lists it was filed in.
fn unfile(category: &mut ParserCategory, entry: &ActiveParser) {
    category.kinds.remove(&entry.decl);
    let tables = &mut category.tables;
    let (table, list) = if entry.leading {
        (&mut tables.leading_table, &mut tables.leading_parsers)
    } else {
        (&mut tables.trailing_table, &mut tables.trailing_parsers)
    };
    match filing(&entry.parser.info.first_tokens) {
        Filing::Indexed(keys) => {
            for key in keys {
                table
                    .list_mut(key.clone())
                    .retain(|e| e.decl_name != entry.decl);
                table.remove_if_empty(&key);
            }
        }
        Filing::Unindexed => list.retain(|e| e.decl_name != entry.decl),
    }
}

/// Decrements the count of `key`; `true` when it reached 0 (and was removed).
fn decrement_token(map: &mut BTreeMap<String, u32>, key: &str) -> bool {
    if let Some(n) = map.get_mut(key) {
        *n -= 1;
        if *n == 0 {
            map.remove(key);
            return true;
        }
    }
    false
}

fn decrement_kind(map: &mut HashMap<SyntaxNodeKind, u32>, key: &SyntaxNodeKind) {
    if let Some(n) = map.get_mut(key) {
        *n -= 1;
        if *n == 0 {
            map.remove(key);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::{FirstTokens, ParserInfo};

    fn parser(first: &str) -> Parser {
        // The symbol's information: first token and token `first`.
        let info = ParserInfo::symbol(first);
        assert_eq!(
            info.first_tokens,
            FirstTokens::Tokens(vec![Arc::from(first)])
        );
        // These tests look at the tables only; the function is never called.
        Parser::new(info, Arc::new(|_, _| {}))
    }

    fn entry(decl: &str, first: &str) -> ActiveParser {
        ActiveParser {
            cat: Name::mk_simple("term"),
            decl: Name::dotted(decl),
            leading: true,
            prio: 1000,
            parser: parser(first),
        }
    }

    fn list(state: &OrderedState, token: &str) -> Vec<String> {
        state.tables()[&Name::mk_simple("term")]
            .tables
            .leading_table
            .get(&Name::mk_simple(token))
            .iter()
            .map(|e| e.decl_name.to_string())
            .collect()
    }

    #[test]
    fn lists_are_newest_first_by_insertion_time_and_removal_keeps_order() {
        let mut s = OrderedState::new();
        s.add_category(
            Name::mk_simple("term"),
            CategoryDecl {
                decl_name: Name::anonymous(),
                behavior: LeadingIdentBehavior::Default,
            },
        );
        let t = |module, reg_index| EntryTier::Imported { module, reg_index };
        s.insert(t(2, 0), entry("c", "x")).expect("insert c");
        s.insert(t(1, 5), entry("b", "x")).expect("insert b");
        s.insert(t(1, 1), entry("a", "x")).expect("insert a");
        s.insert(
            EntryTier::InFile {
                step: 0,
                activation: 0,
                module: 0,
                index: 0,
            },
            entry("d", "x"),
        )
        .expect("insert d");
        assert_eq!(list(&s, "x"), ["d", "c", "b", "a"]);
        let snapshot = s.clone();
        s.remove(&Name::mk_simple("term"), &Name::dotted("c"))
            .expect("remove c");
        assert_eq!(list(&s, "x"), ["d", "b", "a"]);
        assert_eq!(list(&snapshot, "x"), ["d", "c", "b", "a"]);
        assert_eq!(s.token_counts().get("x"), Some(&3));
        assert!(s.token_table().contains("x"));
        assert!(s.has_kind(&Name::dotted("d")));
        assert!(!s.has_kind(&Name::dotted("c")));
        assert!(matches!(
            s.insert(t(9, 9), entry("a", "y")),
            Err(StateError::AlreadyActive(_))
        ));
        same_as_rebuilt(&s);
        same_as_rebuilt(&snapshot);
    }

    /// `retier` re-stamps when the order holds (the lists stay, new insertions file by the new
    /// times) and refuses a change of the order or a missing time.
    #[test]
    fn retier_keeps_the_order_or_refuses() {
        let mut s = OrderedState::new();
        s.add_category(
            Name::mk_simple("term"),
            CategoryDecl {
                decl_name: Name::anonymous(),
                behavior: LeadingIdentBehavior::Default,
            },
        );
        let t = |module, reg_index| EntryTier::Imported { module, reg_index };
        s.insert(t(1, 0), entry("a", "x")).expect("insert a");
        s.insert(t(3, 0), entry("b", "x")).expect("insert b");
        let shifted = |e: &ActiveParser| match e.decl.to_string().as_str() {
            "a" => Some(t(10, 0)),
            "b" => Some(t(30, 0)),
            _ => None,
        };
        let mut r = s.retier(&shifted).expect("the order holds");
        assert_eq!(
            r.tier_of(&Name::mk_simple("term"), &Name::dotted("b")),
            Some(t(30, 0))
        );
        assert_eq!(list(&r, "x"), ["b", "a"]);
        r.insert(t(20, 0), entry("c", "x")).expect("insert c");
        assert_eq!(list(&r, "x"), ["b", "c", "a"]);
        same_as_rebuilt(&r);
        let swapped = |e: &ActiveParser| match e.decl.to_string().as_str() {
            "a" => Some(t(30, 0)),
            _ => Some(t(10, 0)),
        };
        assert!(matches!(
            s.retier(&swapped),
            Err(RetierError::OrderChanged(_))
        ));
        let missing = |e: &ActiveParser| (e.decl.to_string() == "a").then_some(t(1, 0));
        assert!(matches!(s.retier(&missing), Err(RetierError::NoTime(_))));
    }

    /// The incremental tables and token table equal those built from scratch.
    fn same_as_rebuilt(s: &OrderedState) {
        let rebuilt = s.build_tables();
        assert_eq!(s.tables().len(), rebuilt.len());
        for (name, cat) in &rebuilt {
            let inc = &s.tables()[name];
            assert_eq!(inc.kinds, cat.kinds);
            let lists = |c: &ParserCategory| -> Vec<(String, Vec<String>)> {
                let t = &c.tables;
                let names = |l: &[TableEntry]| l.iter().map(|e| e.decl_name.to_string()).collect();
                let mut out: Vec<(String, Vec<String>)> = Vec::new();
                for (k, l) in t.leading_table.iter() {
                    out.push((format!("L{k}"), names(l)));
                }
                for (k, l) in t.trailing_table.iter() {
                    out.push((format!("T{k}"), names(l)));
                }
                out.push(("L*".to_owned(), names(&t.leading_parsers)));
                out.push(("T*".to_owned(), names(&t.trailing_parsers)));
                out
            };
            assert_eq!(lists(inc), lists(cat));
        }
        assert_eq!(s.token_table().values(), s.build_token_table().values());
        assert_eq!(*s.token_counts(), s.build_token_counts());
        assert_eq!(*s.kind_counts(), s.build_kind_counts());
    }

    #[test]
    fn incremental_tables_equal_rebuilt_ones_in_any_order_of_changes() {
        let mut s = OrderedState::new();
        let t = |module, reg_index| EntryTier::Imported { module, reg_index };
        // Entries before the category exists, then the category, then more in mixed order.
        s.insert(t(5, 0), entry("e", "x")).expect("insert e");
        s.add_category(
            Name::mk_simple("term"),
            CategoryDecl {
                decl_name: Name::anonymous(),
                behavior: LeadingIdentBehavior::Default,
            },
        );
        same_as_rebuilt(&s);
        for (m, d, tk) in [
            (3, "c", "x"),
            (7, "g", "y"),
            (1, "a", "x"),
            (4, "d", "y"),
            (9, "i", "x"),
        ] {
            s.insert(t(m, 0), entry(d, tk)).expect("insert");
            same_as_rebuilt(&s);
        }
        let snapshot = s.clone();
        for d in ["c", "i", "g"] {
            s.remove(&Name::mk_simple("term"), &Name::dotted(d))
                .expect("remove");
            same_as_rebuilt(&s);
        }
        assert!(!s.token_table().contains("zz"));
        s.remove(&Name::mk_simple("term"), &Name::dotted("d"))
            .expect("remove d");
        // The last parser with `y` left: the token and the key are gone.
        assert!(!s.token_table().contains("y"));
        same_as_rebuilt(&s);
        same_as_rebuilt(&snapshot);
        assert!(snapshot.token_table().contains("y"));
        assert!(s.remove_category(&Name::mk_simple("term")));
        same_as_rebuilt(&s);
    }
}
