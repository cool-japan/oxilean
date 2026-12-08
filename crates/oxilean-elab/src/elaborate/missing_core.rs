//! What OxiLean knows about the names it cannot resolve: Lean's library and the declarations of
//! this file it did not elaborate.
//!
//! OxiLean's environment is its own prelude, not Lean's library, and its elaborator lacks Lean's
//! core (instance resolution, metavariables, `match` compilation, `do` elaboration, auto-bound
//! implicits). So a name the elaborator does not find is not the user's error by itself. This
//! module keeps the two lists the names verdict ([`crate::verdict::names`]) consults:
//!
//! - the constants of Lean's library that every Lean file has (`data/lean_init_names.txt`, the
//!   constants of the pinned Lean's `Init`), [`lean_library_has`];
//! - the declarations of the file being elaborated that OxiLean did not elaborate, with their
//!   lines ([`note_file_gap`], [`file_gap_entry`]);
//!
//! and the sentences of the notations OxiLean's prelude does not define (`+`, `≤`, `++`, …:
//! Lean elaborates them through a type class). The verdict itself (which name is Lean's
//! "Unknown identifier", which is a limit of OxiLean) is [`crate::verdict::names`]; a failure is
//! charged to the user only with its certificate.

use super::types::ElabError;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::OnceLock;

/// The constants of Lean's `Init`, front-coded (see `data/front_code.py`).
const LEAN_INIT_NAMES: &str = include_str!("../../data/lean_init_names.txt");

/// The decoded names, sorted.
fn lean_names() -> &'static [String] {
    static NAMES: OnceLock<Vec<String>> = OnceLock::new();
    NAMES.get_or_init(|| {
        let mut names = Vec::with_capacity(40_000);
        let mut prev = String::new();
        for line in LEAN_INIT_NAMES.lines() {
            if line.starts_with('#') || line.is_empty() {
                continue;
            }
            let Some((shared, rest)) = line.split_once('\t') else {
                continue;
            };
            let shared = shared.parse::<usize>().unwrap_or(0);
            let mut name: String = prev.chars().take(shared).collect();
            name.push_str(rest);
            prev.clone_from(&name);
            names.push(name);
        }
        names.sort();
        names.dedup();
        names
    })
}

/// Whether `name` is a constant of Lean's library that every Lean file has (`Init`).
pub fn lean_library_has(name: &str) -> bool {
    lean_names()
        .binary_search_by(|n| n.as_str().cmp(name))
        .is_ok()
}

/// The notation whose head the parser writes as `head` (the legacy operator heads of
/// `oxilean_parse::notation_system::LEGACY_HEADS`), with the symbol as written and the function
/// Lean elaborates it to.
pub fn notation_of_head(head: &str) -> Option<(&'static str, &'static str)> {
    Some(match head {
        "+" => ("+", "HAdd.hAdd"),
        "-" => ("-", "HSub.hSub"),
        "*" => ("*", "HMul.hMul"),
        "/" => ("/", "HDiv.hDiv"),
        "%" => ("%", "HMod.hMod"),
        "^" => ("^", "HPow.hPow"),
        "&&" => ("&&", "and"),
        "||" => ("||", "or"),
        "Lt" => ("<", "LT.lt"),
        "Le" => ("≤", "LE.le"),
        "Gt" => (">", "GT.gt"),
        "Ge" => ("≥", "GE.ge"),
        "Neg" => ("-", "Neg.neg"),
        "Ne" => ("≠", "Ne"),
        "Not" => ("¬", "Not"),
        "HAppend" => ("++", "HAppend.hAppend"),
        _ => return None,
    })
}

/// The sentence of a notation OxiLean does not elaborate.
pub fn unsupported_notation(symbol: &str, lean_fn: &str) -> ElabError {
    ElabError::not_elaborated(format!(
        "OxiLean does not elaborate the notation `{symbol}` yet: Lean elaborates it as `{lean_fn}`, \
         through a type class, and OxiLean's prelude has neither that class nor instance resolution"
    ))
}

/// The sentence of a constant of Lean's library.
pub fn library_constant(name: &str) -> ElabError {
    ElabError::limit(
        crate::verdict::LimitKind::LibraryConstant,
        format!(
        "`{name}` is a constant of Lean's library, which OxiLean does not load (it has its own \
         prelude only): OxiLean does not elaborate what uses it yet"
    ),
    )
}

thread_local! {
    /// The declarations of the file being elaborated that OxiLean did not elaborate: name (as
    /// written and with its namespace) to its 1-based line.
    static FILE_GAPS: RefCell<HashMap<String, usize>> = RefCell::new(HashMap::new());
}

thread_local! {
    /// The declarations of the file being elaborated that OxiLean checked (status `checked`):
    /// their types are Lean's, so a certificate may rest on them (section 2.6 of the design).
    static FILE_CHECKED: RefCell<std::collections::HashSet<String>> =
        RefCell::new(std::collections::HashSet::new());
}

/// Forgets the declarations noted by [`note_file_gap`] and [`note_file_checked`] (at the start
/// of a file).
pub fn clear_file_gaps() {
    FILE_GAPS.with(|g| g.borrow_mut().clear());
    FILE_CHECKED.with(|g| g.borrow_mut().clear());
}

/// Notes that the declaration `name` of this file was checked.
pub fn note_file_checked(name: &str) {
    FILE_CHECKED.with(|g| {
        g.borrow_mut().insert(name.to_string());
    });
}

/// Whether the declaration `name` of this file was checked.
pub fn file_checked(name: &str) -> bool {
    FILE_CHECKED.with(|g| g.borrow().contains(name))
}

/// Notes that the declaration `name` (at 1-based `line`) was not elaborated, so a later use of
/// the name is not reported as an unknown identifier.
///
/// `name` is the declaration's full name (its namespace included) and `line` the line of its
/// own command. A name noted twice keeps its first line: the first command that declares it
/// (a later one is Lean's "has already been declared").
pub fn note_file_gap(name: &str, line: usize) {
    FILE_GAPS.with(|g| {
        g.borrow_mut().entry(name.to_string()).or_insert(line);
    });
}

/// The line of the declaration `name` of this file that OxiLean did not elaborate.
pub fn file_gap(name: &str) -> Option<usize> {
    file_gap_entry(name).map(|(_, line)| line)
}

/// The declaration of this file OxiLean did not elaborate that the full name `name` refers
/// to, with the line of that declaration's own command: `name` itself, or the LONGEST dotted
/// prefix of `name` that is one (`o.x` when `o` is one; `Point.origin.x` when `Point.origin` or
/// `Point` is one). The gaps are noted under their full names (namespace included), so a
/// shorter name written inside a namespace or under `open` is resolved by the caller through
/// the namespaces in force ([`crate::verdict::names`]).
pub fn file_gap_entry(name: &str) -> Option<(String, usize)> {
    FILE_GAPS.with(|g| {
        let gaps = g.borrow();
        let parts: Vec<&str> = name.split('.').collect();
        (1..=parts.len()).rev().find_map(|k| {
            let prefix = parts[..k].join(".");
            gaps.get(&prefix).map(|line| (prefix, *line))
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn library_names_decode() {
        for n in [
            "IO",
            "Option",
            "id",
            "List.length",
            "Nat.succ_ne_zero",
            "HAppend",
            "ReaderT",
        ] {
            assert!(lean_library_has(n), "{n}");
        }
        for n in ["foo_unknown", "Nat.bar_baz", "hp_typo", "anonymous"] {
            assert!(!lean_library_has(n), "{n}");
        }
        assert!(lean_names().len() > 30_000);
    }

    #[test]
    fn gaps_are_found_by_full_name_and_longest_prefix() {
        clear_file_gaps();
        note_file_gap("Demo.fib", 3);
        note_file_gap("o", 5);
        note_file_gap("Point", 1);
        note_file_gap("Point.origin", 7);
        // A gap is found by its full name or a dotted prefix of one, never by a last component
        // alone (`fib` for `Demo.fib` resolves only inside `Demo` or under `open Demo`, which the
        // names verdict tries: `crate::verdict::names::gap_through_namespaces`).
        assert_eq!(file_gap("Demo.fib"), Some(3));
        assert_eq!(file_gap("fib"), None);
        assert_eq!(
            file_gap_entry("Demo.fib.x"),
            Some(("Demo.fib".to_string(), 3))
        );
        assert_eq!(file_gap_entry("o.x"), Some(("o".to_string(), 5)));
        assert_eq!(
            file_gap_entry("Point.origin.x"),
            Some(("Point.origin".to_string(), 7))
        );
        assert_eq!(file_gap_entry("Point.mk"), Some(("Point".to_string(), 1)));
        assert_eq!(file_gap_entry("foo"), None);
        clear_file_gaps();
        assert_eq!(file_gap("Demo.fib"), None);
        assert!(unsupported_notation("+", "HAdd.hAdd").is_unsupported());
        assert!(library_constant("IO").is_unsupported());
    }
}
