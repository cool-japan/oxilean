//! **The moment before an `open N (x)` or an `export`**, kept for a reader that asks later what
//! the command can stand for (step S4w: [`super::deferred`], [`super::targets`]).
//!
//! The tables are values that share what they have in common with the later ones
//! (`env::shared`), so a moment answers as it did when the command came, whatever the file
//! declares or closes afterwards.
//!
//! A moment holds the moments of the commands before it (its possible open declarations and its
//! alias sets hold theirs). Taking down the last one would go through all of them one inside the
//! other, a few calls on the stack for each: some thousand such commands in a file ended the
//! process. So a moment hands its tables to a queue of the thread, and only the outermost one
//! empties it ([`Drop`]).

use super::open::{OpenState, Tables};
use super::possible::{Opens, PossibleOpens};
use crate::env::decls::FileDecls;
use crate::env::names::NamespaceSet;
use crate::name::Name;
use crate::parser::OpenDecl;
use std::cell::{Cell, RefCell};

/// The tables and the scope of one moment.
#[derive(Debug)]
pub(super) struct Moment {
    decls: FileDecls,
    namespaces: NamespaceSet,
    pub(super) possible: PossibleOpens,
    opens: Opens,
    curr_namespace: Name,
}

impl Moment {
    /// The moment of `tables` with the scope `st`.
    pub(super) fn new(tables: &Tables<'_>, st: &OpenState) -> Moment {
        Moment {
            decls: tables.decls.clone(),
            namespaces: tables.namespaces.clone(),
            possible: tables.possible.clone(),
            opens: tables.possible.kept_opens(&st.open_decls),
            curr_namespace: st.curr_namespace.clone(),
        }
    }

    pub(super) fn tables(&self) -> Tables<'_> {
        Tables {
            decls: &self.decls,
            namespaces: &self.namespaces,
            possible: &self.possible,
        }
    }

    /// The scope: `openDecls` newest first, and the current namespace.
    pub(super) fn state(&self) -> OpenState {
        let mut open_decls: Vec<OpenDecl> = self.opens.values().cloned().collect();
        open_decls.reverse();
        OpenState {
            open_decls,
            curr_namespace: self.curr_namespace.clone(),
        }
    }
}

thread_local! {
    /// The tables of moments that are taken down.
    static TAKEN: RefCell<Vec<(FileDecls, PossibleOpens)>> = const { RefCell::new(Vec::new()) };
    /// A moment of this thread empties the queue.
    static EMPTYING: Cell<bool> = const { Cell::new(false) };
}

impl Drop for Moment {
    fn drop(&mut self) {
        let mut own = Some((
            std::mem::take(&mut self.decls),
            std::mem::take(&mut self.possible),
        ));
        // At the end of a thread the queue may be gone: then the tables go here.
        let queued = TAKEN.try_with(|taken| taken.borrow_mut().extend(own.take()));
        if queued.is_err() || EMPTYING.try_with(|e| e.replace(true)).unwrap_or(true) {
            return;
        }
        // The borrow ends before the tables go: what they hold is queued in turn.
        while let Ok(Some(tables)) = TAKEN.try_with(|taken| taken.borrow_mut().pop()) {
            drop(tables);
        }
        let _ = EMPTYING.try_with(|e| e.set(false));
    }
}
