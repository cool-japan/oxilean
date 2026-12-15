//! Auto-generated module structure

pub mod expr_traits;
pub mod fixture_traits;
pub mod flatsubstitution_traits;
pub mod focusstack_traits;
pub mod functions;
/// The id types (moved out of `types.rs` by wave E1 step S0).
pub mod ids;
pub mod labelset_traits;
pub mod literal_traits;
pub mod minheap_traits;
/// `Node`, the child edge of an `Expr` (moved out of `types.rs` by wave E1 step S0).
pub mod node;
mod node_facts;
#[cfg(test)]
mod node_facts_tests;
pub mod pathbuf_traits;
pub mod prefixcounter_traits;
pub mod rewriteruleset_traits;
pub mod smallmap_traits;
pub mod stackcalc_traits;
pub mod statsummary_traits;
pub mod stringpool_traits;
#[cfg(test)]
mod structural_hash_tests;
pub mod transformstat_traits;
pub mod types;
pub mod windowiterator_traits;
pub mod writeonce_traits;

// Re-export all types
pub use expr_traits::*;
pub use fixture_traits::*;
pub use flatsubstitution_traits::*;
pub use focusstack_traits::*;
pub use functions::*;
pub use ids::*;
pub use labelset_traits::*;
pub use literal_traits::*;
pub use minheap_traits::*;
pub use node::*;
pub use pathbuf_traits::*;
pub use prefixcounter_traits::*;
pub use rewriteruleset_traits::*;
pub use smallmap_traits::*;
pub use stackcalc_traits::*;
pub use statsummary_traits::*;
pub use stringpool_traits::*;
pub use transformstat_traits::*;
pub use types::*;
pub use windowiterator_traits::*;
pub use writeonce_traits::*;
