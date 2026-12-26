//! **The list of the possible open declarations for a reader that needs few of them** (step
//! S4w): after `k` opened identifiers below an absorbed name the list has 2^k entries, and a
//! structure's parent that every entry but the last one's hides, or a name with macro scopes,
//! which no entry puts in doubt, made all of them. [`super::Walk`] makes the first
//! [`WALKED`] entries as the list algorithm did; a reader that wants more gets them from here.
//!
//! **The first entries that are shown** ([`first_shown`]; a name without macro scopes). An
//! entry whose `hiding` list holds the identifier is read by nobody; what has to be known of it
//! is only what later identifiers make of it. Let `P` be the first `m` entries of the list as
//! the loop of the next identifier goes over it.
//!
//! *Lemma.* From `P` alone the loop makes the first entries of the next identifier, in the
//! order of the list: it goes over the entries in their order, and one made from an entry behind
//! `P` comes behind all that `P` gives (what the namespace walk and the scope gave comes before
//! both and is kept with the identifier). What is made is behind `P` in the list of the identifier
//! after it, so `P` stays a beginning of that list, also when a command's start takes out the
//! entries that are not stored: it takes them out of `P` and of the rest alike. Once something is left
//! out nothing is added to `P`, for the place behind it is not known.
//!
//! So where the list is longer than `P` an identifier that hides the round costs nothing, and one
//! that shows its entries gives the first of them. If the reader stops at one of those it stops at
//! the entry the list would have stopped it at: the identifiers before it that showed anything had
//! been gone through whole. If it does not, `m` is doubled and the walk begins again; what is
//! asked twice changes nothing (`env::names::each_asked` hands every name over once). *Stored*
//! means the same as in the list: an entry equals an earlier one only with the same `hiding`
//! list, so where it is shown the earlier one was shown too, by an identifier gone through whole.
//! An absorbed entry that is shown puts the asked name in doubt, so a parent's reader stops at the
//! first one that is not the structure itself or settled, and `m` stays small.
//!
//! **The entries that can matter** ([`within`]; a name with macro scopes). No such name is ever in
//! doubt: only a constant that is held or an alias with the same macro scopes answers. An
//! absorbed entry gives longer names only, so one that is no beginning of such a name (the
//! [`Interest`]) and all that is made from it ask nothing that is held. They are left out; the others keep
//! their order.

#[cfg(feature = "instrument-faults")]
use super::super::TrackerFault;
use super::{Item, Open, PossibleOpens};
use crate::command::names::{is_private_name, private_to_user_name};
use crate::env::decls::FileDecls;
use crate::name::{MacroScopesView, Name};
use crate::parser::OpenDecl;
use std::collections::HashSet;
use std::ops::ControlFlow;

/// How many entries a reader makes as the list algorithm did before the walks of this module
/// take over: a choice of the encoding, the answers are the same.
pub(super) const WALKED: usize = 4_096;

/// The same for names with macro scopes, where an `export` goes over the entries once per
/// namespace.
pub(super) const WALKED_SCOPED: usize = 64;

/// The absorbed entries that can matter for a name with macro scopes.
#[derive(Clone, Debug, Default)]
pub(in crate::env::context) struct Interest {
    /// Every beginning of one of them matters.
    whole: Vec<Name>,
    /// Every beginning of what one of them ENDS with.
    ends: Vec<Name>,
    /// Identifiers that stand for something else (`_root_`, those of explicit open
    /// declarations): every beginning of one, and one with a beginning of `ends` behind it.
    replaced: Vec<Name>,
}

/// `n` without its last `parts` components.
fn above(n: &Name, parts: usize) -> Name {
    (0..parts).fold(n.clone(), |n, _| n.get_prefix())
}

/// The components of `n` from `from` on.
fn behind(n: &Name, from: usize) -> Name {
    let parts = n.components().into_iter().skip(from);
    parts.fold(Name::anonymous(), |acc, c| Name::mk_component(&acc, c))
}

/// The names of `held` with the macro scopes of `of` that end with its name, without that end.
fn before_name<'a>(held: impl IntoIterator<Item = &'a Name>, of: &Name) -> Vec<Name> {
    let of = of.extract_macro_scopes();
    let scopes = |v: &MacroScopesView| (v.imported.clone(), v.ctx.clone(), v.scopes.clone());
    let mut out: Vec<Name> = held
        .into_iter()
        .map(|n| n.extract_macro_scopes())
        .filter(|v| scopes(v) == scopes(&of) && of.name.is_suffix_of(&v.name))
        .map(|v| above(&v.name, of.name.get_num_parts()))
        .collect();
    out.sort();
    out.dedup();
    out
}

/// The constants the file holds and the alias names that have macro scopes, and the user name
/// of each private one.
pub(in crate::env::context) fn held_with_macro_scopes(decls: &FileDecls) -> Vec<Name> {
    let names = decls.own.names().chain(decls.alias_keys());
    let mut out: Vec<Name> = names.filter(|n| n.has_macro_scopes()).cloned().collect();
    out.extend(decls.imported.known_constants().scoped.iter().cloned());
    let user: Vec<Name> = out
        .iter()
        .filter(|n| is_private_name(n))
        .map(private_to_user_name)
        .collect();
    out.extend(user);
    out
}

impl Interest {
    /// For the resolution of `round`: `S ++ round`.
    pub(super) fn of_round(held: &[Name], round: &Name) -> Interest {
        Interest {
            whole: before_name(held, round),
            ..Interest::default()
        }
    }

    /// For the namespaces `ns` can be, where `ns` has macro scopes: `S ++ ns` is registered.
    pub(in crate::env::context) fn of_namespaces(registered: &[Name], ns: &Name) -> Interest {
        Interest {
            whole: before_name(registered, ns),
            ..Interest::default()
        }
    }

    /// For the namespaces `ns` can be in the resolution of `ns ++ id`, where `id` has macro
    /// scopes: a held name ends with `S ++ ns ++ id`, or with what is left of it behind one of
    /// `replaced`.
    pub(in crate::env::context) fn of_targets(
        held: &[Name],
        tail: &Name,
        replaced: Vec<Name>,
    ) -> Interest {
        Interest {
            whole: Vec::new(),
            ends: before_name(held, tail),
            replaced,
        }
    }

    fn begins_an_end(&self, n: &Name) -> bool {
        self.ends.iter().any(|t| {
            let parts = t.get_num_parts();
            (0..=parts).any(|from| n.is_prefix_of(&behind(t, from)))
        })
    }

    /// Whether the absorbed entry `n`, or one made from it, can matter.
    fn holds(&self, n: &Name) -> bool {
        self.whole.iter().any(|w| n.is_prefix_of(w))
            || self.begins_an_end(n)
            || self.replaced.iter().any(|y| {
                n.is_prefix_of(y)
                    || (y.is_prefix_of(n) && self.begins_an_end(&behind(n, y.get_num_parts())))
            })
    }
}

/// How a walk of this module ended.
pub(super) enum Ended {
    /// The reader stopped it.
    Stopped,
    /// Everything that is shown was handed over.
    Whole,
    /// Not everything: a longer beginning is needed.
    Short,
}

/// The loop of [`super::Walk`] over entries of which some are left out.
struct Loop<'a> {
    possible: &'a PossibleOpens,
    stored: HashSet<(Name, Vec<Name>)>,
    entries: Vec<Open>,
    command: u32,
    /// The most entries kept.
    limit: usize,
    /// Entries were left out: nothing is added any more.
    cut: bool,
    made: usize,
}

impl Loop<'_> {
    fn begin(&mut self, command: u32, turned: &[Name], released: &[Name]) {
        if command != self.command {
            self.entries.retain(|e| e.stored);
            self.command = command;
        }
        for e in self.entries.iter_mut() {
            e.absorbed |= turned.contains(&e.name);
            e.absorbed &= !released.contains(&e.name);
        }
    }

    /// One result of the present identifier; whether it is an entry of the list.
    fn keep(&mut self, name: &Name, absorbed: bool, command: u32, hiding: &[Name]) -> bool {
        self.made += 1;
        let stored = !self.possible.absorbed.is_dropped(command, name, hiding)
            && self.stored.insert((name.clone(), hiding.to_vec()));
        if self.entries.len() >= self.limit {
            self.cut = true;
        }
        if !self.cut {
            self.entries.push(Open {
                name: name.clone(),
                absorbed,
                stored,
            });
        }
        stored
    }
}

/// Goes over the list for `round`: with `limit`, over what the first `limit` entries give; with
/// `interest`, over the entries that can matter. The answer: how it ended, and how many entries
/// were made.
pub(super) fn walk(
    possible: &PossibleOpens,
    round: Option<&Name>,
    limit: Option<usize>,
    interest: Option<&Interest>,
    visit: &mut dyn FnMut(&OpenDecl) -> ControlFlow<()>,
) -> (Ended, usize) {
    let mut l = Loop {
        possible,
        stored: HashSet::new(),
        entries: Vec::new(),
        command: 0,
        limit: limit.unwrap_or(usize::MAX),
        cut: false,
        made: 0,
    };
    for item in possible.items.values() {
        let (id, command, hiding, turned, released, first, listed) = match &**item {
            Item::Explicit(decls) => {
                if decls.iter().try_for_each(&mut *visit).is_break() {
                    return (Ended::Stopped, l.made);
                }
                continue;
            }
            Item::Deferred(open) => {
                if round.is_some() && open.each(round, true, visit).is_break() {
                    return (Ended::Stopped, l.made);
                }
                continue;
            }
            Item::Step {
                id,
                command,
                hiding,
                turned,
                released,
                first,
                listed,
            } => (id, *command, hiding, turned, released, first, listed),
        };
        l.begin(command, turned, released);
        let shown = !round.is_some_and(|r| hiding.contains(r));
        let short = l.cut;
        if short && !shown {
            continue;
        }
        let mut found: HashSet<Name> = HashSet::new();
        let before = l.entries.len();
        let mut at = 0;
        while at < first.len() + before {
            let made = match first.get(at) {
                Some((name, absorbed)) => Some((name.clone(), *absorbed)),
                None => {
                    let e = &l.entries[at - first.len()];
                    let name = e.name.append(id);
                    if e.absorbed && !id.has_macro_scopes() {
                        Some((name, true))
                    } else {
                        listed.get(&name).copied().map(|absorbed| (name, absorbed))
                    }
                }
            };
            at += 1;
            let made = made.filter(|(name, absorbed)| {
                (!absorbed || interest.is_none_or(|i| i.holds(name))) && found.insert(name.clone())
            });
            let Some((name, absorbed)) = made else {
                continue;
            };
            let stored = l.keep(&name, absorbed, command, hiding);
            if stored && shown {
                let decl = OpenDecl::Simple {
                    ns: name,
                    except: hiding.clone(),
                };
                if visit(&decl).is_break() {
                    return (Ended::Stopped, l.made);
                }
            }
            if l.cut && !shown {
                break;
            }
        }
        if short {
            #[cfg(feature = "instrument-faults")]
            if possible.fault == TrackerFault::LateShownForgotten {
                continue;
            }
            return (Ended::Short, l.made);
        }
    }
    (Ended::Whole, l.made)
}

/// Everything `round` is shown, in the order of the list, until `visit` breaks: over longer and
/// longer beginnings of the list. The answer: whether the reader stopped it, and the most entries
/// made.
pub(super) fn first_shown(
    possible: &PossibleOpens,
    round: &Name,
    from: usize,
    visit: &mut dyn FnMut(&OpenDecl) -> ControlFlow<()>,
) -> (ControlFlow<()>, usize) {
    let mut limit = from.max(1);
    loop {
        match walk(possible, Some(round), Some(limit), None, visit) {
            (Ended::Stopped, made) => return (ControlFlow::Break(()), made),
            (Ended::Whole, made) => return (ControlFlow::Continue(()), made),
            (Ended::Short, _) => limit = limit.saturating_mul(2),
        }
    }
}

/// The entries that can matter, in the order of the list, until `visit` breaks; the answer as that
/// of [`first_shown`].
pub(super) fn within(
    possible: &PossibleOpens,
    round: Option<&Name>,
    interest: &Interest,
    visit: &mut dyn FnMut(&OpenDecl) -> ControlFlow<()>,
) -> (ControlFlow<()>, usize) {
    match walk(possible, round, None, Some(interest), visit) {
        (Ended::Stopped, made) => (ControlFlow::Break(()), made),
        (_, made) => (ControlFlow::Continue(()), made),
    }
}
