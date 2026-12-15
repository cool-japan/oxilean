//! Identifiers of free variables.
//!
//! Moved out of `types.rs` by wave E1 step S0 (no change of content); step S6.1 makes
//! `FVarId` a `Name` and adds `MVarId` here (decision K1.b).

/// Unique identifier for free variables.
///
/// Free variables are used during elaboration and type checking to represent
/// local hypotheses.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct FVarId(pub u64);
impl FVarId {
    /// Create a new free variable ID.
    pub fn new(id: u64) -> Self {
        FVarId(id)
    }
}
impl FVarId {
    /// Return the underlying integer ID.
    pub fn raw(self) -> u64 {
        self.0
    }
}
/// Generator for fresh free variable IDs.
///
/// Produces a strictly increasing sequence of unique IDs.
#[derive(Debug, Default)]
pub struct FVarIdGen {
    next: u64,
}
impl FVarIdGen {
    /// Create a new generator starting at 0.
    pub fn new() -> Self {
        Self::default()
    }
    /// Produce the next fresh ID.
    pub fn fresh(&mut self) -> FVarId {
        let id = FVarId::new(self.next);
        self.next += 1;
        id
    }
    /// Peek at the next ID without consuming it.
    pub fn peek(&self) -> FVarId {
        FVarId::new(self.next)
    }
    /// Reset the generator.
    pub fn reset(&mut self) {
        self.next = 0;
    }
    /// Return the current counter value.
    pub fn current(&self) -> u64 {
        self.next
    }
}
