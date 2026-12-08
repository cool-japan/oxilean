//! **Independent references for the information the driver files** (W9 instrument, items I1 and
//! I3; the W8 leftovers check's findings F1 and F4).
//!
//! Gold records the union of the active parsers' tokens and the active entries, never what one
//! entry carries, and never what an `open … in` activates while a command is parsed. Both gaps
//! are closed here with the one other record of Lean's that exists: the grammar dump's `parser`
//! records, read as raw JSON fields ([`RawParser`]), never through the loader, the compiler, the
//! scoped index or the builder.
//!
//! * [`RecordCheck`] (I3): every record whose information the driver's builder hands out (the
//!   entries of the header, of each command and of every activation, whatever the route) is
//!   compared, once per distinct record (toolchain and Mathlib records once per pass, a file's
//!   own records once per file), with what Lean stored in it: the collected tokens as a list
//!   (Lean's `collectTokens []` order, duplicates kept), the first tokens (kind and list), and
//!   the filing Lean's `addLeadingParser` / `addTrailingParser` derive from them (the
//!   deduplicated first tokens as keys of the table, or the list tried at every token). The
//!   first filing of each record is also looked up in the state's actual tables. Every alias of
//!   a file's environment is compared with its record (declaration, kind, stack size,
//!   `autoGroupArgs`, arity); an alias whose value is a parser is compared with real Lean's
//!   information of its declaration (`tests/fixtures/parser_info.out`) where that fixture has it.
//! * [`open_in_reference`] (I1): for a command with an open declaration, the entries the
//!   activations add and the token table after them, computed from the raw scoped records of
//!   the activated namespaces (the imported ones of the modules the file loads, ordered by this
//!   module's own computation of (position of the module in the file's order, `reg_index`); then
//!   the file's own records registered before the command, by `reg_index`), skipping the keys
//!   already active. Compared per entry (category, declaration, the tokens of the added entry's
//!   information against the record's), as an ordered list, and as the token table of both
//!   routes of the `open … in` check.

use super::builder::{CompiledParsers, Handed, RecordOrigin};
use super::dump::{DumpRoot, FileDump, RawParser};
use super::table::Gate;
use oxilean_syntax::env::{EntryTier, OrderedState};
use oxilean_syntax::module::ModuleOrder;
use oxilean_syntax::name::Name;
use oxilean_syntax::parser::{AliasValue, FirstTokens, Parser, ParserInfo};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// Real Lean's information of the toolchain's parser-typed constants (`C` lines).
const PARSER_INFO_FIXTURE: &str = include_str!("../fixtures/parser_info.out");

/// The names of the expectations of the reference checks.
pub mod check {
    /// I3: distinct records whose tokens differ from the stored list.
    pub const RECORD_TOKENS: &str = "records whose handed-out tokens differ from the record's stored list (Lean's collectTokens order, duplicates kept; I3)";
    /// I3: distinct records whose first tokens differ.
    pub const RECORD_FIRST: &str =
        "records whose handed-out first tokens differ from the record's (kind and list; I3)";
    /// I3: distinct records whose filing differs.
    pub const RECORD_FILING: &str = "records whose filing from the handed-out information differs from Lean's (addLeadingParser / addTrailingParser on the stored first tokens; I3)";
    /// I3: first filings found elsewhere in the state's tables.
    pub const RECORD_FILED: &str =
        "records whose first filing in the state's tables is not where Lean files the record (I3)";
    /// I3: records handed out without a raw record.
    pub const RECORD_MISSING: &str =
        "records handed out for which the dump has no raw record of that origin (I3)";
    /// I3: distinct records checked, per origin.
    pub fn records(origin: &str) -> String {
        format!("distinct {origin} records whose information was handed out and checked (I3)")
    }
    /// I3: first filings looked up in the state's tables.
    pub const RECORD_FILED_CHECKED: &str =
        "first filings of distinct records looked up in the state's tables (I3)";
    /// I3: aliases compared with their records.
    pub const ALIASES: &str = "distinct aliases compared with their records (I3)";
    /// I3: aliases that differ from their records.
    pub const ALIASES_DIFFERENT: &str = "aliases whose declaration, kind, stack size, autoGroupArgs or arity differ from their records (I3)";
    /// I3: parser-valued aliases compared with real Lean's information.
    pub const ALIASES_INFO: &str = "parser-valued aliases compared with real Lean's information of their declaration (tests/fixtures/parser_info.out; I3)";
    /// I3: parser-valued aliases whose information differs from real Lean's.
    pub const ALIASES_INFO_DIFFERENT: &str =
        "parser-valued aliases whose information differs from real Lean's (I3)";
    /// I1: commands whose activations agree with the reference.
    pub const OPEN_IN_REF_AGREE: &str = "open … in: the entries the activations add and the token tables of both routes equal the reference from the dump's scoped records (I1)";
    /// I1: commands that disagree.
    pub const OPEN_IN_REF_DISAGREE: &str =
        "open … in: activations that disagree with the reference from the dump's records (I1)";
    /// I1: entries the reference adds.
    pub const OPEN_IN_REF_ENTRIES: &str =
        "open … in: entries the activations add, summed over the commands (I1)";
}

/// The pins of the I3 and I1 checks, from the first run (W9 instrument; logged in the progress
/// log before they were set).
pub mod pinned {
    /// Distinct toolchain records handed out in a pass.
    pub const CORE_RECORDS: u64 = 1_128;
    /// Distinct Mathlib records handed out in a pass.
    pub const MATHLIB_RECORDS: u64 = 1_794;
    /// Records of the files' own dumps handed out (once per file).
    pub const FILE_RECORDS: u64 = 932;
    /// First filings looked up in the state's tables.
    pub const FILED_CHECKED: u64 = 3_852;
    /// Distinct aliases compared.
    pub const ALIASES: u64 = 77;
    /// Parser-valued aliases compared with real Lean's information.
    pub const ALIASES_INFO: u64 = 39;
    /// Entries the open … in activations add, summed.
    pub const OPEN_IN_ENTRIES: u64 = 52_583;
    /// Records whose compiled tokens equal the stored ones as multisets only.
    pub const TOKENS_ORDER_ONLY: u64 = 0;
    /// Parser-valued aliases without real Lean's information in the fixture.
    pub const ALIASES_WITHOUT_REFERENCE: u64 = 8;
    /// Function-valued aliases.
    pub const ALIASES_FUNCTION: u64 = 30;
}

/// Lean's filing of a parser: leading or trailing, and the keys of the table (deduplicated,
/// in order) or `None` for the list tried at every token.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LeanFiling {
    /// The category.
    pub cat: Name,
    /// Leading (`true`) or trailing.
    pub leading: bool,
    /// The keys, or `None` for the any-list.
    pub keys: Option<Vec<Name>>,
}

/// The first tokens of a raw record: (`k`, `toks`).
fn raw_first(raw: &RawParser) -> (String, Vec<String>) {
    let k = raw
        .first_tokens
        .as_ref()
        .and_then(|f| f.get("k"))
        .and_then(serde_json::Value::as_str)
        .unwrap_or("")
        .to_owned();
    (k, raw.first_token_list())
}

/// The first tokens of an information value as (`k`, `toks`).
fn info_first(first: &FirstTokens) -> (String, Vec<String>) {
    let list = |l: &[oxilean_syntax::token::Token]| l.iter().map(|t| t.to_string()).collect();
    match first {
        FirstTokens::Epsilon => ("epsilon".to_owned(), Vec::new()),
        FirstTokens::Unknown => ("unknown".to_owned(), Vec::new()),
        FirstTokens::Tokens(l) => ("tokens".to_owned(), list(l)),
        FirstTokens::OptTokens(l) => ("optTokens".to_owned(), list(l)),
    }
}

/// `tks.map Name.mkSimple |>.eraseDups` for `tokens tks` / `optTokens tks`, else `None`.
fn lean_keys(k: &str, toks: &[String]) -> Option<Vec<Name>> {
    if k != "tokens" && k != "optTokens" {
        return None;
    }
    let mut keys: Vec<Name> = Vec::new();
    for t in toks {
        let key = Name::mk_simple(t);
        if !keys.contains(&key) {
            keys.push(key);
        }
    }
    Some(keys)
}

/// Lean's filing of a raw record (from its stored first tokens; the stored `filed` must agree).
pub fn raw_filing(raw: &RawParser) -> LeanFiling {
    let (k, toks) = raw_first(raw);
    LeanFiling {
        cat: raw.cat.clone(),
        leading: raw.leading,
        keys: lean_keys(&k, &toks),
    }
}

/// Where the state's tables hold the declaration `decl` of category `cat`: for each side the
/// keys (sorted) and whether it is in the any-list; `None` when the category is not a category
/// of the state.
pub fn filed_in_state(state: &OrderedState, cat: &Name, decl: &Name) -> Option<String> {
    let c = state.tables().get(cat)?;
    let t = &c.tables;
    let mut out = String::new();
    for (side, table, any) in [
        ("leading", &t.leading_table, &t.leading_parsers),
        ("trailing", &t.trailing_table, &t.trailing_parsers),
    ] {
        let mut keys: Vec<String> = table
            .iter()
            .filter(|(_, l)| l.iter().any(|e| e.decl_name == *decl))
            .map(|(k, _)| k.to_string())
            .collect();
        keys.sort();
        let in_any = any.iter().any(|e| e.decl_name == *decl);
        if !keys.is_empty() || in_any {
            out.push_str(&format!("{side} keys {keys:?} any {in_any};"));
        }
    }
    Some(out)
}

/// The same description of a [`LeanFiling`] (what [`filed_in_state`] must print).
pub fn lean_filing_text(f: &LeanFiling) -> String {
    let side = if f.leading { "leading" } else { "trailing" };
    match &f.keys {
        Some(keys) => {
            let mut keys: Vec<String> = keys.iter().map(ToString::to_string).collect();
            keys.sort();
            format!("{side} keys {keys:?} any false;")
        }
        None => format!("{side} keys [] any true;"),
    }
}

/// The raw record of an origin.
pub fn raw_record<'a>(
    dump: &'a DumpRoot,
    local: Option<&'a super::dump::RawLayer>,
    origin: RecordOrigin,
    cat: &Name,
    decl: &Name,
) -> Option<&'a RawParser> {
    match origin {
        RecordOrigin::Core => dump.core.find_decl(cat, decl),
        RecordOrigin::Mathlib => dump.mathlib.find_decl(cat, decl),
        RecordOrigin::File => local.and_then(|l| l.find_decl(cat, decl)),
    }
}

/// Real Lean's information of a constant as the fixture writes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LeanInfo {
    /// `(k, toks)` of the first tokens.
    pub first: (String, Vec<String>),
    /// The collected tokens in order.
    pub tokens: Vec<String>,
    /// The collected kinds, sorted.
    pub kinds: Vec<String>,
}

fn decode_hex(hex: &str) -> String {
    let bytes: Vec<u8> = (0..hex.len() / 2)
        .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).expect("hex"))
        .collect();
    String::from_utf8(bytes).expect("UTF-8")
}

fn decode_name(text: &str) -> Name {
    if text == "-" {
        return Name::anonymous();
    }
    text.split('/').fold(Name::anonymous(), |acc, part| {
        if let Some(hex) = part.strip_prefix('s') {
            Name::mk_str(&acc, &decode_hex(hex))
        } else if let Some(digits) = part.strip_prefix('n') {
            Name::mk_num(&acc, digits.parse().expect("a numeric component"))
        } else {
            panic!("bad component {part:?} in {text:?}")
        }
    })
}

fn hex_list(field: &str) -> Vec<String> {
    let (length, items) = field.split_once(';').expect("a list with its length");
    let length: usize = length.parse().expect("a list length");
    if length == 0 {
        return Vec::new();
    }
    let out: Vec<String> = items.split(',').map(decode_hex).collect();
    assert_eq!(out.len(), length, "list {field:?}");
    out
}

fn fixture_first(field: &str) -> (String, Vec<String>) {
    match field.split_once(':') {
        Some((k, rest)) => (k.to_owned(), hex_list(rest)),
        None => (field.to_owned(), Vec::new()),
    }
}

/// The `C` lines of `tests/fixtures/parser_info.out` by constant.
pub fn lean_constants() -> HashMap<Name, LeanInfo> {
    let mut out = HashMap::new();
    for line in PARSER_INFO_FIXTURE.lines() {
        let fields: Vec<&str> = line.split('\t').collect();
        if let ["C", name, first, tokens, kinds] = fields.as_slice() {
            out.insert(
                decode_name(name),
                LeanInfo {
                    first: fixture_first(first),
                    tokens: hex_list(tokens),
                    kinds: hex_list(kinds),
                },
            );
        }
    }
    out
}

/// The information of a value as the fixture writes it.
pub fn lean_info_of(info: &ParserInfo) -> LeanInfo {
    let mut kinds: Vec<String> = info.kinds().iter().map(ToString::to_string).collect();
    kinds.sort();
    LeanInfo {
        first: info_first(&info.first_tokens),
        tokens: info.tokens().iter().map(|t| t.to_string()).collect(),
        kinds,
    }
}

/// The raw alias records of the dump's two environments by alias (`<env>.aliases.jsonl`, read
/// as JSON values; Mathlib's file repeats the toolchain's aliases with `new_here` false).
fn raw_aliases(dump: &DumpRoot) -> HashMap<(RecordOrigin, Name), serde_json::Value> {
    let mut out = HashMap::new();
    for (env, origin) in [
        ("core", RecordOrigin::Core),
        ("mathlib", RecordOrigin::Mathlib),
    ] {
        let path = dump.root.join(format!("{env}.aliases.jsonl"));
        let text =
            std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        for line in text.lines().filter(|l| !l.is_empty()) {
            let v: serde_json::Value =
                serde_json::from_str(line).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            let alias = v
                .get("alias")
                .and_then(serde_json::Value::as_str)
                .and_then(|a| Name::from_display(a).ok())
                .unwrap_or_else(|| panic!("{}: an alias without its name", path.display()));
            out.insert((origin, alias), v);
        }
    }
    out
}

/// The counts and samples of [`RecordCheck`].
#[derive(Default, Debug)]
pub struct RecordCounts {
    /// Distinct records checked per origin.
    pub records: BTreeMap<RecordOrigin, u64>,
    /// Records whose tokens differ (as lists).
    pub tokens_different: u64,
    /// Of these, those equal as multisets (only the order differs).
    pub tokens_order_only: u64,
    /// Records whose first tokens differ.
    pub first_different: u64,
    /// Records whose filing differs.
    pub filing_different: u64,
    /// Records handed out without a raw record.
    pub missing: u64,
    /// Records whose stored `filed` contradicts their stored first tokens.
    pub stored_filed_inconsistent: u64,
    /// First filings looked up in the state's tables.
    pub filed_checked: u64,
    /// First filings found elsewhere.
    pub filed_different: u64,
    /// Distinct aliases compared.
    pub aliases: u64,
    /// Aliases that differ from their records.
    pub aliases_different: u64,
    /// Parser-valued aliases compared with real Lean's information.
    pub aliases_info: u64,
    /// Of these, different.
    pub aliases_info_different: u64,
    /// Parser-valued aliases without a line in real Lean's fixture (reported).
    pub aliases_info_without_reference: u64,
    /// Function-valued aliases: Lean stores no information for them (reported).
    pub aliases_function: u64,
}

/// I3: the per-record comparison of the builder's information with the dump's records.
pub struct RecordCheck {
    seen: HashSet<(RecordOrigin, Name, Name)>,
    seen_aliases: HashSet<(RecordOrigin, Name)>,
    raw_aliases: HashMap<(RecordOrigin, Name), serde_json::Value>,
    lean: HashMap<Name, LeanInfo>,
    /// The counts so far.
    pub n: RecordCounts,
}

impl RecordCheck {
    /// A check over the records of `dump`.
    pub fn new(dump: &DumpRoot) -> RecordCheck {
        RecordCheck {
            seen: HashSet::new(),
            seen_aliases: HashSet::new(),
            raw_aliases: raw_aliases(dump),
            lean: lean_constants(),
            n: RecordCounts::default(),
        }
    }

    /// Compares the records `handed` out for the file `key` (each the first time it is seen:
    /// base records once per pass, the file's own once per file).
    pub fn records(
        &mut self,
        dump: &DumpRoot,
        fd: &FileDump<'_>,
        key: &str,
        handed: &[Handed],
        gate: &mut Gate,
    ) {
        let mut file_seen: HashSet<(Name, Name)> = HashSet::new();
        for h in handed {
            let first = match h.origin {
                RecordOrigin::File => file_seen.insert((h.cat.clone(), h.decl.clone())),
                o => self.seen.insert((o, h.cat.clone(), h.decl.clone())),
            };
            if !first {
                continue;
            }
            *self.n.records.entry(h.origin).or_default() += 1;
            let Some(raw) = raw_record(dump, fd.local.as_ref(), h.origin, &h.cat, &h.decl) else {
                self.n.missing += 1;
                gate.sample(format!(
                    "{key}: {} record {}:{} handed out, not in the dump",
                    h.origin.name(),
                    h.cat,
                    h.decl
                ));
                continue;
            };
            let ours: Vec<String> = h.info.tokens().iter().map(|t| t.to_string()).collect();
            if ours != raw.tokens {
                self.n.tokens_different += 1;
                let mut a = ours.clone();
                let mut b = raw.tokens.clone();
                a.sort();
                b.sort();
                if a == b {
                    self.n.tokens_order_only += 1;
                }
                gate.sample(format!(
                    "{key}: {} record {}:{}: tokens {ours:?}, stored {:?}",
                    h.origin.name(),
                    h.cat,
                    h.decl,
                    raw.tokens
                ));
            }
            let ours_first = info_first(&h.info.first_tokens);
            let stored_first = raw_first(raw);
            if ours_first != stored_first {
                self.n.first_different += 1;
                gate.sample(format!(
                    "{key}: {} record {}:{}: first tokens {ours_first:?}, stored {stored_first:?}",
                    h.origin.name(),
                    h.cat,
                    h.decl
                ));
            }
            let lean = raw_filing(raw);
            let stored_any = raw.filed.as_deref() == Some("any");
            if stored_any != lean.keys.is_none() {
                self.n.stored_filed_inconsistent += 1;
            }
            let ours_filing = LeanFiling {
                cat: h.cat.clone(),
                leading: raw.leading,
                keys: lean_keys(&ours_first.0, &ours_first.1),
            };
            if ours_filing != lean {
                self.n.filing_different += 1;
                gate.sample(format!(
                    "{key}: {} record {}:{}: filing {ours_filing:?}, Lean's {lean:?}",
                    h.origin.name(),
                    h.cat,
                    h.decl
                ));
            }
        }
    }

    /// Compares the first filings of records the state reports (`filed`: origin, category,
    /// declaration, where the state's tables hold it) with Lean's filing of the raw records.
    pub fn filings(
        &mut self,
        dump: &DumpRoot,
        fd: &FileDump<'_>,
        key: &str,
        filed: &[(RecordOrigin, Name, Name, Option<String>)],
        gate: &mut Gate,
    ) {
        for (origin, cat, decl, actual) in filed {
            let Some(raw) = raw_record(dump, fd.local.as_ref(), *origin, cat, decl) else {
                continue;
            };
            self.n.filed_checked += 1;
            let want = lean_filing_text(&raw_filing(raw));
            if actual.as_deref() != Some(want.as_str()) {
                self.n.filed_different += 1;
                gate.sample(format!(
                    "{key}: {}:{decl} filed {actual:?}, Lean files it {want:?}",
                    cat
                ));
            }
        }
    }

    /// Compares every alias of the file's environment (each once per pass) with its record.
    pub fn aliases(&mut self, builder: &CompiledParsers, key: &str, gate: &mut Gate) {
        for (alias, entry) in builder.alias_entries() {
            let origin = if self
                .raw_aliases
                .contains_key(&(RecordOrigin::Core, alias.clone()))
            {
                RecordOrigin::Core
            } else {
                RecordOrigin::Mathlib
            };
            if !self.seen_aliases.insert((origin, alias.clone())) {
                continue;
            }
            self.n.aliases += 1;
            let Some(raw) = self.raw_aliases.get(&(origin, alias.clone())) else {
                self.n.aliases_different += 1;
                gate.sample(format!("{key}: alias {alias} has no record"));
                continue;
            };
            let s = |k: &str| raw.get(k).and_then(serde_json::Value::as_str);
            let arity = match &entry.value {
                AliasValue::Const(_) => 0,
                AliasValue::Unary(_) => 1,
                AliasValue::Binary(_) => 2,
            };
            let same = s("decl") == Some(entry.decl_name.to_string().as_str())
                && s("kind").map(Name::from_display).and_then(Result::ok) == entry.kind
                && raw.get("stack_size").and_then(serde_json::Value::as_u64)
                    == entry.stack_sz.map(|n| n as u64)
                && raw
                    .get("auto_group_args")
                    .and_then(serde_json::Value::as_bool)
                    == Some(entry.auto_group_args)
                && raw.get("arity").and_then(serde_json::Value::as_u64) == Some(arity);
            if !same {
                self.n.aliases_different += 1;
                gate.sample(format!(
                    "{key}: alias {alias} differs from its record {raw}"
                ));
            }
            match &entry.value {
                AliasValue::Const(p) => self.alias_info(alias, &entry.decl_name, p, gate),
                _ => self.n.aliases_function += 1,
            }
        }
    }

    fn alias_info(&mut self, alias: &Name, decl: &Name, p: &Parser, gate: &mut Gate) {
        let Some(lean) = self.lean.get(decl) else {
            self.n.aliases_info_without_reference += 1;
            return;
        };
        self.n.aliases_info += 1;
        let ours = lean_info_of(&p.info);
        if ours != *lean {
            self.n.aliases_info_different += 1;
            gate.sample(format!(
                "alias {alias} ({decl}): information {ours:?}, real Lean {lean:?}"
            ));
        }
    }

    /// The expectations of the check.
    pub fn finish(&self, gate: &mut Gate) {
        let n = &self.n;
        for (origin, pinned) in [
            (RecordOrigin::Core, pinned::CORE_RECORDS),
            (RecordOrigin::Mathlib, pinned::MATHLIB_RECORDS),
            (RecordOrigin::File, pinned::FILE_RECORDS),
        ] {
            gate.expect(
                &check::records(origin.name()),
                pinned,
                n.records.get(&origin).copied().unwrap_or(0),
            );
        }
        gate.expect(check::RECORD_MISSING, 0, n.missing);
        gate.expect(check::RECORD_TOKENS, 0, n.tokens_different);
        gate.pin(
            "of these, equal as multisets (only the order differs)",
            pinned::TOKENS_ORDER_ONLY,
            n.tokens_order_only,
        );
        gate.expect(check::RECORD_FIRST, 0, n.first_different);
        gate.expect(check::RECORD_FILING, 0, n.filing_different);
        gate.expect(
            "records whose stored `filed` contradicts their stored first tokens",
            0,
            n.stored_filed_inconsistent,
        );
        gate.expect(
            check::RECORD_FILED_CHECKED,
            pinned::FILED_CHECKED,
            n.filed_checked,
        );
        gate.expect(check::RECORD_FILED, 0, n.filed_different);
        gate.expect(check::ALIASES, pinned::ALIASES, n.aliases);
        gate.expect(check::ALIASES_DIFFERENT, 0, n.aliases_different);
        gate.expect(check::ALIASES_INFO, pinned::ALIASES_INFO, n.aliases_info);
        gate.expect(check::ALIASES_INFO_DIFFERENT, 0, n.aliases_info_different);
        gate.pin(
            "parser-valued aliases whose declaration real Lean's fixture does not list (no reference: Mathlib's aliases)",
            pinned::ALIASES_WITHOUT_REFERENCE,
            n.aliases_info_without_reference,
        );
        gate.pin(
            "function-valued aliases (Lean stores no information of a function; compared by their records only)",
            pinned::ALIASES_FUNCTION,
            n.aliases_function,
        );
    }
}

/// The raw scoped records of the toolchain and Mathlib dumps that a file's activations can add:
/// per namespace, the records whose registering module the file loads (`has_data`, not the
/// file's own module), ordered by (position of the module in the file's order, `reg_index`),
/// computed here from the raw fields.
pub fn imported_scoped<'d>(
    dump: &'d DumpRoot,
    order: &ModuleOrder,
    main_module: &Name,
) -> HashMap<Name, Vec<&'d RawParser>> {
    let mut by_ns: HashMap<Name, Vec<(usize, u32, &'d RawParser)>> = HashMap::new();
    for raw in dump.core.parsers.iter().chain(dump.mathlib.parsers.iter()) {
        if raw.scope != "scoped" || raw.reg_module == *main_module {
            continue;
        }
        let Some(ns) = &raw.ns else { continue };
        let Some(pos) = order.position(&raw.reg_module) else {
            continue;
        };
        if !order.get(&raw.reg_module).is_some_and(|m| m.has_data) {
            continue;
        }
        by_ns
            .entry(ns.clone())
            .or_default()
            .push((pos, raw.reg_index.unwrap_or(0), raw));
    }
    by_ns
        .into_iter()
        .map(|(ns, mut l)| {
            l.sort_by_key(|(pos, index, _)| (*pos, *index));
            (ns, l.into_iter().map(|(_, _, r)| r).collect())
        })
        .collect()
}

/// The file's own raw scoped records with the command that registers each (the first command
/// whose lines hold the record's position; the comparison side reads the oracles' lines).
pub fn in_file_scoped<'a>(
    local: Option<&'a super::dump::RawLayer>,
    own: &[&'a RawParser],
    key: &str,
    lines: &[(usize, usize)],
) -> HashMap<Name, Vec<(usize, &'a RawParser)>> {
    let from_file_dump = local.is_some();
    let records: Vec<&RawParser> = match local {
        Some(l) => l.parsers.iter().filter(|r| r.scope == "scoped").collect(),
        None => own.to_vec(),
    };
    let same_file = |f: &str| f == key || key.strip_suffix(f).is_some_and(|dir| dir.ends_with('/'));
    let mut by_ns: HashMap<Name, Vec<(usize, &RawParser)>> = HashMap::new();
    for raw in records {
        let Some(ns) = &raw.ns else { continue };
        let within = |line: usize, end_line: usize| -> bool {
            match (from_file_dump, raw.cmd_line, raw.line, raw.file.as_deref()) {
                (true, Some(l), _, _) => line <= l && l <= end_line,
                (_, _, Some(l), Some(f)) if same_file(f) => {
                    line <= l && raw.end_line.unwrap_or(l) <= end_line
                }
                _ => false,
            }
        };
        if let Some(j) = lines.iter().position(|(a, b)| within(*a, *b)) {
            by_ns.entry(ns.clone()).or_default().push((j, raw));
        }
    }
    for l in by_ns.values_mut() {
        l.sort_by_key(|(_, r)| r.reg_index.unwrap_or(0));
    }
    by_ns
}

/// What the reference says an `open … in` check of one command must see.
pub struct OpenInReference {
    /// The entries the activations add, in Lean's order: (category, declaration, stored tokens).
    pub added: Vec<(Name, Name, Vec<String>)>,
    /// The token table after the activations.
    pub tokens: BTreeSet<String>,
}

/// I1: the reference of the activations of the namespaces `resolved` (in order) of command `k`
/// over the state `state` (the snapshot's entries) with the namespaces `active` already
/// activated; `imported` and `in_file` from [`imported_scoped`] and [`in_file_scoped`].
pub fn open_in_reference(
    state: &OrderedState,
    active: &[Name],
    resolved: &[Name],
    imported: &HashMap<Name, Vec<&RawParser>>,
    in_file: &HashMap<Name, Vec<(usize, &RawParser)>>,
    k: usize,
) -> OpenInReference {
    let mut done: BTreeSet<Name> = active.iter().cloned().collect();
    let mut keys: HashSet<(Name, Name)> = HashSet::new();
    let mut added = Vec::new();
    let mut tokens: BTreeSet<String> = state
        .token_table()
        .values()
        .iter()
        .map(|t| t.to_string())
        .collect();
    for ns in resolved {
        if !done.insert(ns.clone()) {
            continue;
        }
        let from_imports = imported.get(ns).into_iter().flatten().copied();
        let from_file = in_file
            .get(ns)
            .into_iter()
            .flatten()
            .filter(|(j, _)| *j < k)
            .map(|(_, r)| *r);
        for raw in from_imports.chain(from_file) {
            let key = (raw.cat.clone(), raw.decl.clone());
            if state.contains(&key.0, &key.1) || !keys.insert(key.clone()) {
                continue;
            }
            tokens.extend(raw.tokens.iter().cloned());
            added.push((key.0, key.1, raw.tokens.clone()));
        }
    }
    OpenInReference { added, tokens }
}

/// The entries the direct route added to `after` (the snapshot's state after the activations):
/// those at an [`EntryTier::OpenIn`] tier, in the state's order, with their information's
/// tokens.
pub fn open_in_added(after: &OrderedState) -> Vec<(Name, Name, Vec<String>)> {
    let mut out: Vec<(EntryTier, Name, Name, Vec<String>)> = after
        .entries()
        .filter(|(tier, _)| matches!(tier, EntryTier::OpenIn { .. }))
        .map(|(tier, e)| {
            (
                tier,
                e.cat.clone(),
                e.decl.clone(),
                e.parser
                    .info
                    .tokens()
                    .iter()
                    .map(|t| t.to_string())
                    .collect(),
            )
        })
        .collect();
    out.sort_by_key(|a| a.0);
    out.into_iter().map(|(_, c, d, t)| (c, d, t)).collect()
}

/// The comparison of one command: the direct route's added entries and both token tables with
/// the reference. Returns the first difference.
pub fn compare_open_in(
    reference: &OpenInReference,
    direct: &[(Name, Name, Vec<String>)],
    direct_tokens: &BTreeSet<String>,
    through_tokens: &BTreeSet<String>,
) -> Result<(), String> {
    if direct.len() != reference.added.len() {
        return Err(format!(
            "{} entries added, the reference adds {}",
            direct.len(),
            reference.added.len()
        ));
    }
    for (ours, theirs) in direct.iter().zip(&reference.added) {
        if (&ours.0, &ours.1) != (&theirs.0, &theirs.1) {
            return Err(format!(
                "added {}:{} where the reference adds {}:{}",
                ours.0, ours.1, theirs.0, theirs.1
            ));
        }
        if ours.2 != theirs.2 {
            return Err(format!(
                "{}:{}: tokens {:?}, stored {:?}",
                ours.0, ours.1, ours.2, theirs.2
            ));
        }
    }
    if *direct_tokens != reference.tokens {
        return Err("the direct route's token table differs from the reference".to_owned());
    }
    if *through_tokens != reference.tokens {
        return Err("the token table through ParserEnv differs from the reference".to_owned());
    }
    Ok(())
}

/// The tokens of a token table as a set.
pub fn token_set(table: &oxilean_syntax::token::TokenTable) -> BTreeSet<String> {
    table.values().iter().map(|t| t.to_string()).collect()
}
