//! Auto-generated module structure

pub mod enverror_traits;
pub mod envstats_traits;
pub mod fixture_traits;
pub mod flatsubstitution_traits;
pub mod focusstack_traits;
pub mod functions;
pub mod labelset_traits;
/// What the kernel checker asks of an environment (wave E1, K2.b).
pub mod lookup;
#[cfg(test)]
mod lookup_tests;
pub mod minheap_traits;
pub mod pathbuf_traits;
pub mod prefixcounter_traits;
pub mod quot;
/// The port of Lean's `environment::add_quot` (`src/kernel/quot.cpp`); filled by wave E1 step S1.
pub mod quot_lean;
pub mod rewriteruleset_traits;
pub mod smallmap_traits;
pub mod stackcalc_traits;
pub mod statsummary_traits;
pub mod stringpool_traits;
pub mod transformstat_traits;
pub mod types;
pub mod windowiterator_traits;
pub mod writeonce_traits;

// Re-export all types
pub use enverror_traits::*;
pub use envstats_traits::*;
pub use fixture_traits::*;
pub use flatsubstitution_traits::*;
pub use focusstack_traits::*;
pub use functions::*;
pub use labelset_traits::*;
pub(crate) use lookup::refuse_if_unfinished;
pub use lookup::{
    refuse_storage_failure, unknown_constant, Checked, Extending, KernelEnv, KernelEnvMut,
};
pub use minheap_traits::*;
pub use pathbuf_traits::*;
pub use prefixcounter_traits::*;
pub use quot::{
    canonical_quot_level_params, canonical_quot_sound_level_params, canonical_quot_sound_type,
    canonical_quot_type, quot_sound_name,
};
pub use rewriteruleset_traits::*;
pub use smallmap_traits::*;
pub use stackcalc_traits::*;
pub use statsummary_traits::*;
pub use stringpool_traits::*;
pub use transformstat_traits::*;
pub use types::*;
pub use windowiterator_traits::*;
pub use writeonce_traits::*;
