//! **Names by how they begin** (step S4w, part A): whether one of many names begins with a given
//! one, for the sets of targets (`env::context`, module `targets`), which ask it of the constants
//! and of the names the rules of [`super::generated`] compare a name with.
//!
//! The constants of the imports are some hundred thousand and the same for every command of a
//! file, so their [`KnownNames`] is made at the first question and kept
//! ([`super::decls::ImportedDecls`]): one set of targets of many is made in the time its own names
//! take. Made anew for each set they were three quarters of its cost.

use crate::command::names::private_to_user_name;
use crate::name::Name;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::sync::OnceLock;

/// The first component of `n`.
fn first(n: &Name) -> Name {
    n.components().first().map_or_else(Name::anonymous, |c| {
        Name::mk_component(&Name::anonymous(), *c)
    })
}

/// The order of two names by their components from the front (a name before every longer one
/// that begins with it).
fn from_the_front(a: &Name, b: &Name) -> Ordering {
    let (x, y) = (a.components(), b.components());
    for (x, y) in x.iter().zip(&y) {
        if x != y {
            let of = |c| Name::mk_component(&Name::anonymous(), c);
            return of(*x).cmp(&of(*y));
        }
    }
    x.len().cmp(&y.len())
}

/// The names of one first component; sorted by [`from_the_front`] once one of them is asked for.
#[derive(Debug, Default)]
struct Beginning {
    names: Vec<Name>,
    sorted: OnceLock<Vec<Name>>,
}

impl Beginning {
    fn sorted(&self) -> &[Name] {
        self.sorted.get_or_init(|| {
            let mut out = self.names.clone();
            out.sort_by(from_the_front);
            out.dedup();
            out
        })
    }
}

/// Names, each with its user name, by their first component.
#[derive(Debug, Default)]
pub(crate) struct KnownNames {
    by_first: HashMap<Name, Beginning>,
    /// The planted fault of the test of the work: every name of the first component is compared.
    #[cfg(feature = "instrument-faults")]
    one_by_one: bool,
}

#[cfg(test)]
thread_local! {
    /// How many names of an index this thread compared with a name asked for.
    static COMPARED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Counts a comparison, for the test that pins the work of a question.
fn note_compared() {
    #[cfg(test)]
    COMPARED.set(COMPARED.get() + 1);
}

impl KnownNames {
    /// Adds `n` and its user name.
    pub(crate) fn add(&mut self, n: &Name) {
        let user = private_to_user_name(n);
        if user != *n {
            self.add_one(user);
        }
        self.add_one(n.clone());
    }

    fn add_one(&mut self, n: Name) {
        let of = self.by_first.entry(first(&n)).or_default();
        of.names.push(n);
        of.sorted.take();
    }

    /// All names and their user names, in no particular order.
    pub(crate) fn iter(&self) -> impl Iterator<Item = &Name> {
        self.by_first.values().flat_map(|of| &of.names)
    }

    /// Whether one of the names begins with `n`, which has a component.
    pub(crate) fn begins_one(&self, n: &Name) -> bool {
        let Some(of) = self.by_first.get(&first(n)) else {
            return false;
        };
        let sorted = of.sorted();
        #[cfg(feature = "instrument-faults")]
        if self.one_by_one {
            let mut begins = sorted.iter();
            return begins.any(|m| {
                note_compared();
                n.is_prefix_of(m)
            });
        }
        let at = sorted.partition_point(|m| {
            note_compared();
            from_the_front(m, n) == Ordering::Less
        });
        sorted.get(at).is_some_and(|m| n.is_prefix_of(m))
    }
}

/// The constants of the imports a file sees, for the questions about all of them.
#[derive(Debug, Default)]
pub(crate) struct KnownConstants {
    /// By how they begin. The names are kept here alone: a second list of all of them put a file
    /// with one set above the list it replaces in peak memory (5 MB, step S4w, the second fix).
    pub(crate) beginnings: KnownNames,
    /// Those with macro scopes.
    pub(crate) scoped: Vec<Name>,
}

impl KnownConstants {
    /// The index of `names`.
    pub(crate) fn of<'a>(names: impl Iterator<Item = &'a Name>) -> KnownConstants {
        let mut out = KnownConstants::default();
        for n in names {
            out.beginnings.add(n);
            if n.has_macro_scopes() {
                out.scoped.push(n.clone());
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The names compared for one question about each of `n` names of one namespace, at most.
    fn most_compared(n: usize, prepare: &dyn Fn(&mut KnownNames)) -> usize {
        let mut of = KnownNames::default();
        prepare(&mut of);
        let names: Vec<Name> = (0..n).map(|i| Name::dotted(&format!("A.c{i}"))).collect();
        names.iter().for_each(|m| of.add(m));
        let asked = names.iter().map(|m| {
            COMPARED.set(0);
            assert!(of.begins_one(m));
            COMPARED.get()
        });
        asked.max().unwrap_or_default()
    }

    /// A question compares as many names as a search in halves does, not all of them (the final
    /// check of step S4w, part A, F5).
    #[test]
    fn a_question_compares_few_names() {
        assert!(most_compared(1_000, &|_| ()) <= 11);
        assert!(most_compared(4_000, &|_| ()) <= 13);
    }

    #[cfg(feature = "instrument-faults")]
    #[test]
    fn the_count_of_compared_names_sees_a_search_through_all() {
        assert_eq!(most_compared(1_000, &|of| of.one_by_one = true), 1_000);
    }

    /// Against the plain search over all names.
    #[test]
    fn a_name_that_begins_another() {
        let mut names: Vec<Name> = ["A.B.c", "A.B", "A.Ba", "A", "B.x.y", "Z.B"]
            .map(Name::dotted)
            .to_vec();
        let private = Name::mk_num(&Name::dotted("_private.M.N"), 0);
        names.push(private.append(&Name::dotted("U.v")));
        names.push(Name::mk_num(&Name::dotted("A.B"), 2));
        let of = KnownConstants::of(names.iter());
        let users = names.iter().map(private_to_user_name);
        let both: Vec<Name> = names.iter().cloned().chain(users).collect();
        let mut asked: Vec<Name> = ["A.b", "A.B.c.d", "Ab", "U.w", "V", "B.x.z", "_private.M.O"]
            .map(Name::dotted)
            .to_vec();
        for n in &both {
            let mut n = n.clone();
            while !n.is_anonymous() {
                asked.push(n.clone());
                n = n.get_prefix();
            }
        }
        for n in &asked {
            let expected = both.iter().any(|m| n.is_prefix_of(m));
            assert_eq!(of.beginnings.begins_one(n), expected, "{n}");
        }
        assert!(of.beginnings.begins_one(&Name::dotted("U")));
        // Each name once, and the user name of the private one.
        let mut held: Vec<Name> = of.beginnings.iter().cloned().collect();
        held.sort_by_key(Name::to_string);
        held.dedup();
        let kept = of.beginnings.iter().count();
        assert_eq!((kept, held.len()), (names.len() + 1, names.len() + 1));
        assert!(of.scoped.is_empty());
    }
}
