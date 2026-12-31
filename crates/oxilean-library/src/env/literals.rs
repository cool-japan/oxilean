//! What the literals of a header stand on, and which operations the kernel
//! computes on them ([`oxilean_kernel::literals`]), judged over the private
//! form of the header's modules.
//!
//! The exported part of a module hides values: at that level `Nat.gcd`,
//! `Nat.land`, `Nat.lor` and `Nat.xor` of Lean's library are axioms
//! ([`crate::exported`]), and an axiom tells nothing about what it computes.
//! The declaration behind it is in the same module file, checked by the kernel
//! when the cache was built and pinned with the rest of the file. So the
//! judgement reads the constants as their modules declare them, whatever part
//! the header loads: the axiom is a name for that declaration, and what is
//! proved of the declaration holds of it.

use std::borrow::Cow;
use std::cell::RefCell;

use oxilean_kernel::literals::Declarations;
use oxilean_kernel::{ConstantInfo, Name};

use crate::closure::DataPart;
use crate::error::LibraryResult;

use super::base::HeaderBase;

/// The constants of a header as their modules declare them.
pub(super) struct PrivateForms<'b> {
    base: &'b HeaderBase,
    /// The modules a constant was read from so far (positions in the header's
    /// module order): where a constant that no exported part has is looked
    /// for, since only the declarations of these modules can name it.
    read: RefCell<Vec<u32>>,
}

impl<'b> PrivateForms<'b> {
    pub(super) fn new(base: &'b HeaderBase) -> Self {
        Self {
            base,
            read: RefCell::new(Vec::new()),
        }
    }

    /// The constant `name` of the module at `module`, as the module declares
    /// it.
    fn in_module(&self, module: u32, name: &Name) -> LibraryResult<Option<ConstantInfo>> {
        match self.base.modules().get(module as usize) {
            Some((part, _)) => part.private_form(name),
            None => Ok(None),
        }
    }

    fn look(&self, name: &Name) -> Option<Cow<'b, ConstantInfo>> {
        let Some((module, _)) = self.base.first_row(name) else {
            let read = self.read.borrow().clone();
            return read
                .into_iter()
                .find_map(|m| self.kept(m, name))
                .map(Cow::Owned);
        };
        let (part, _) = self.base.modules().get(module as usize)?;
        let mut read = self.read.borrow_mut();
        if !read.contains(&module) {
            read.push(module);
        }
        drop(read);
        if part.kind() == DataPart::Exported {
            self.kept(module, name).map(Cow::Owned)
        } else {
            self.base.find(name).map(Cow::Borrowed)
        }
    }

    /// [`PrivateForms::in_module`]; a failure is kept as the base's.
    fn kept(&self, module: u32, name: &Name) -> Option<ConstantInfo> {
        match self.in_module(module, name) {
            Ok(found) => found,
            Err(e) => {
                self.base.latch_in(module, &e);
                None
            }
        }
    }
}

impl Declarations for PrivateForms<'_> {
    fn constant(&self, name: &Name) -> Option<Cow<'_, ConstantInfo>> {
        self.look(name)
    }
}
