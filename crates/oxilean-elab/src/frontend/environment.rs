//! The environments the frontend elaborates in.

use super::prelude::build_prelude;
use oxilean_kernel::Environment;
use std::cell::OnceCell;

/// Which environment to start from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum EnvSetup {
    /// The prelude ([`super::prelude`]): what every caller of the frontend uses. Every constant
    /// of it states what real Lean's constant of the same name states (the prelude oracle,
    /// `crate::verdict::prelude_types`); the std helpers are not in it, because their lemmas are
    /// stated in OxiLean's own terms (`Int.add_comm` with `Int.add`, `eq_true_intro`, …), not
    /// Lean's.
    Prelude,
    /// An empty environment plus the std helpers (what `oxilean check` used before the prelude).
    StdHelpers,
    /// An empty environment plus the omega helper only (what `oxilake check` used).
    OmegaHelper,
    /// An empty environment (what the LSP analysis path, the build executor and the
    /// WebAssembly `check` used).
    Empty,
}

/// The std helpers whose registration failed, with the error (empty when all registered).
pub type HelperFailures = Vec<(&'static str, String)>;

/// Registers the lemmas the legacy automation tactics build their proof terms from (the setups
/// [`EnvSetup::StdHelpers`] and [`EnvSetup::OmegaHelper`]; not the prelude, whose constants
/// state Lean's statements): the omega helper (`Int.le_refl`, `Int.lt_irrefl`, … for `omega` / `nlinarith`
/// certificates), the congruence-closure helper (`Eq.symm`, `congrArg`, … for `cc`) and the
/// polyrith helper (ring lemmas). Lemmas already in `env` are left alone, so calling it twice is
/// harmless. Returns the helpers that failed.
pub fn register_std_helpers(env: &mut Environment) -> HelperFailures {
    let mut failures = Vec::new();
    if let Err(e) = oxilean_std::register_omega_helper(env) {
        failures.push(("omega_helper", e.to_string()));
    }
    if let Err(e) = oxilean_std::register_cc_helper(env) {
        failures.push(("cc_helper", e.to_string()));
    }
    if let Err(e) = oxilean_std::register_polyrith_helper(env) {
        failures.push(("polyrith_helper", e.to_string()));
    }
    failures
}

thread_local! {
    /// The prelude, built once per thread (an `Environment` shares its
    /// terms through `Rc`, so it cannot be shared between threads) and cloned for every use.
    static PRELUDE: OnceCell<Result<Environment, String>> = const { OnceCell::new() };
}

/// The prelude, or the reason it could not be built.
///
/// Built once per thread, then cloned: a clone copies the declaration tables but shares the
/// terms.
pub fn prelude_environment() -> Result<Environment, String> {
    PRELUDE.with(|cell| cell.get_or_init(build_prelude).clone())
}

/// A fresh environment of the given kind, with the helper failures of its setup.
///
/// For [`EnvSetup::Prelude`], a prelude that cannot be built is reported as a failure and an
/// empty environment is returned, so a caller can still elaborate (and will report the missing
/// names).
pub fn environment(setup: EnvSetup) -> (Environment, HelperFailures) {
    match setup {
        EnvSetup::Prelude => match prelude_environment() {
            Ok(env) => (env, Vec::new()),
            Err(e) => (Environment::new(), vec![("prelude", e)]),
        },
        EnvSetup::StdHelpers => {
            let mut env = Environment::new();
            let failures = register_std_helpers(&mut env);
            (env, failures)
        }
        EnvSetup::OmegaHelper => {
            let mut env = Environment::new();
            let failures = match oxilean_std::register_omega_helper(&mut env) {
                Ok(()) => Vec::new(),
                Err(e) => vec![("omega_helper", e.to_string())],
            };
            (env, failures)
        }
        EnvSetup::Empty => (Environment::new(), Vec::new()),
    }
}
