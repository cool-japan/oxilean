//! Index references inside table records, and a visitor over them.
//!
//! A table record (`tools/lean-library-dump/RECORDS.md`, section 4) refers to
//! the pools of its dump by index: name indices and expression indices. Three
//! newtypes keep the kinds apart:
//!
//! * [`ConstRef`]: a name index the record uses as a **constant** (an
//!   instance's `globalName`, a simp lemma's origin, a discrimination-tree
//!   `const` key, …): the cross-check requires it to resolve to a constant;
//! * [`NameRef`]: any other name index (a namespace, a module, a binder or
//!   field name, a syntax kind, a level parameter, a set name);
//! * [`ExprRef`]: an expression index.
//!
//! [`Refs`] visits every reference of a record in place, so one walk serves
//! the cross-check (which reads them) and the cache writer (which re-indexes
//! them into a module's own pools).

use oxicode::{Decode, Encode};
use serde::{Deserialize, Serialize};

/// A name index used as a constant.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, Encode, Decode,
)]
#[serde(transparent)]
pub struct ConstRef(pub u32);

/// A name index that is not (necessarily) a constant.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, Encode, Decode,
)]
#[serde(transparent)]
pub struct NameRef(pub u32);

/// An expression index.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, Encode, Decode,
)]
#[serde(transparent)]
pub struct ExprRef(pub u32);

/// What a name reference stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameRole {
    /// A constant ([`ConstRef`]).
    Constant,
    /// Any other name ([`NameRef`]).
    Other,
}

/// A visitor of the references of a record.
pub trait RefVisitor {
    /// A name index, with its role; the visitor may rewrite it.
    fn name(&mut self, idx: &mut u32, role: NameRole);
    /// An expression index; the visitor may rewrite it.
    fn expr(&mut self, idx: &mut u32);
}

/// A value whose index references can be visited.
pub trait Refs {
    /// Visit every reference of `self`, in field order.
    fn visit_refs(&mut self, v: &mut dyn RefVisitor);
}

impl Refs for ConstRef {
    fn visit_refs(&mut self, v: &mut dyn RefVisitor) {
        v.name(&mut self.0, NameRole::Constant);
    }
}

impl Refs for NameRef {
    fn visit_refs(&mut self, v: &mut dyn RefVisitor) {
        v.name(&mut self.0, NameRole::Other);
    }
}

impl Refs for ExprRef {
    fn visit_refs(&mut self, v: &mut dyn RefVisitor) {
        v.expr(&mut self.0);
    }
}

impl<T: Refs> Refs for Option<T> {
    fn visit_refs(&mut self, v: &mut dyn RefVisitor) {
        if let Some(x) = self {
            x.visit_refs(v);
        }
    }
}

impl<T: Refs> Refs for Vec<T> {
    fn visit_refs(&mut self, v: &mut dyn RefVisitor) {
        for x in self {
            x.visit_refs(v);
        }
    }
}

impl<A: Refs, B: Refs> Refs for (A, B) {
    fn visit_refs(&mut self, v: &mut dyn RefVisitor) {
        self.0.visit_refs(v);
        self.1.visit_refs(v);
    }
}

/// Implement [`Refs`] as "no references" for leaf types.
macro_rules! no_refs {
    ($($t:ty),* $(,)?) => {
        $(impl $crate::tables::refs::Refs for $t {
            fn visit_refs(&mut self, _v: &mut dyn $crate::tables::refs::RefVisitor) {}
        })*
    };
}
pub(crate) use no_refs;

no_refs!(u32, u64, bool, String);

/// Implement [`Refs`] for a struct by visiting the listed fields in order.
macro_rules! refs_struct {
    ($t:ty { $($f:ident),* $(,)? }) => {
        impl $crate::tables::refs::Refs for $t {
            fn visit_refs(&mut self, v: &mut dyn $crate::tables::refs::RefVisitor) {
                let _ = &v;
                $( $crate::tables::refs::Refs::visit_refs(&mut self.$f, v); )*
            }
        }
    };
}
pub(crate) use refs_struct;

/// A visitor that collects every reference (for reading).
#[derive(Debug, Default)]
pub struct Collect {
    /// Name references with their roles, in visit order.
    pub names: Vec<(u32, NameRole)>,
    /// Expression references, in visit order.
    pub exprs: Vec<u32>,
}

impl RefVisitor for Collect {
    fn name(&mut self, idx: &mut u32, role: NameRole) {
        self.names.push((*idx, role));
    }
    fn expr(&mut self, idx: &mut u32) {
        self.exprs.push(*idx);
    }
}

/// Collect the references of a value without changing it.
pub fn collect_refs<T: Refs + Clone>(value: &T) -> Collect {
    let mut c = Collect::default();
    let mut copy = value.clone();
    copy.visit_refs(&mut c);
    c
}
