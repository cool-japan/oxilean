//! The kernel boundary (decision D4): a rejection by OxiLean's kernel of a term the legacy
//! elaborator built is never charged to the user and never printed in the kernel's words.
//!
//! In Lean the user's type errors are elaborator errors; the kernel sees only terms the
//! elaborator has checked. In OxiLean a rejection means only that the legacy elaborator built a
//! wrong term, and nobody can tell from the rejection alone whether the user's text or the
//! elaborator caused it (measured: 32 of 38 kernel errors of the design's corpus stand on
//! declarations Lean accepts). The declaration is the named outcome [`kernel_rejected`].

use super::{Limit, LimitKind};
use oxilean_kernel::KernelError;

/// Why the kernel rejected a term, in words, without any expression of the kernel.
pub fn kernel_reason(err: &KernelError) -> String {
    match err {
        KernelError::TypeMismatch { .. } => {
            "a part of the term does not have the type its place expects".to_string()
        }
        KernelError::UnboundVariable(_) => "the term still contains a local variable".to_string(),
        KernelError::UnknownConstant(c) => {
            format!("the term uses `{c}`, which is not in OxiLean's environment")
        }
        KernelError::UniverseInconsistency { .. } => {
            "two universe levels of the term do not agree".to_string()
        }
        KernelError::NotASort(_) => {
            "a part of the term is used as a type and is not one".to_string()
        }
        KernelError::NotAFunction(_) => {
            "a part of the term is used as a function and is not one".to_string()
        }
        KernelError::Other(text) if text.contains("free variable") => {
            "the term still contains a local variable".to_string()
        }
        KernelError::Other(text) => match universe_evidence(text) {
            Some(reason) => reason,
            None if text.contains("already declared") => {
                "OxiLean's environment already has a constant of this name".to_string()
            }
            None => "the term is not well formed for OxiLean's kernel".to_string(),
        },
        _ => "the term is not well formed for OxiLean's kernel".to_string(),
    }
}

/// The reason of a universe rejection, read from the kernel's own message, only when the message
/// is one of the kernel's universe checks (each names what it found): no reason is given from a
/// mere occurrence of the word "universe" (S2-05 of round 3).
fn universe_evidence(text: &str) -> Option<String> {
    let after = |marker: &str| {
        text.find(marker)
            .map(|i| text[i + marker.len()..].trim().to_string())
    };
    let ticked = |rest: &str| {
        rest.split('`')
            .nth(1)
            .map(str::to_string)
            .filter(|u| !u.is_empty())
    };
    if let Some(rest) = after("universe parameter count mismatch for ") {
        // `C: expected n, got m`
        let (constant, counts) = rest.split_once(": expected ")?;
        let (expected, got) = counts.split_once(", got ")?;
        let expected: usize = expected.trim().parse().ok()?;
        let got: usize = got.trim().parse().ok()?;
        return Some(format!(
            "the term gives `{}` {got} universe level{} where it has {expected} universe \
             parameter{}",
            oxilean_parse::lean_name::to_lean_string(constant.trim()),
            if got == 1 { "" } else { "s" },
            if expected == 1 { "" } else { "s" }
        ));
    }
    if let Some(rest) = after("undeclared universe parameter ") {
        let u = ticked(&rest)?;
        return Some(format!(
            "the term uses the universe parameter `{u}`, which the declaration does not declare"
        ));
    }
    if let Some(rest) = after("duplicate universe parameter ") {
        let u = ticked(&rest)?;
        return Some(format!(
            "the declaration declares the universe parameter `{u}` twice"
        ));
    }
    if text.contains("universe metavariable in kernel-checked declaration") {
        return Some(
            "the term still contains a universe level the elaborator did not determine".to_string(),
        );
    }
    None
}

/// The named outcome of a declaration (`name`, `None` for an `example`) whose term OxiLean's
/// kernel rejected.
pub fn kernel_rejected(name: Option<&str>, err: &KernelError) -> Limit {
    let who = match name {
        Some(n) => format!("'{}'", oxilean_parse::lean_name::to_lean_string(n)),
        None => "this example".to_string(),
    };
    Limit::new(
        LimitKind::KernelRejected,
        format!(
            "OxiLean could not check {who}: its kernel rejected the term the legacy elaborator \
             built ({}). Lean may accept this declaration.",
            kernel_reason(err)
        ),
    )
}

/// The named outcome of a declaration whose statement OxiLean's kernel rejected (no goal is
/// shown for its `by` blocks: goals of an ill-typed statement would be false).
pub fn statement_rejected(name: Option<&str>, err: &KernelError) -> Limit {
    let who = match name {
        Some(n) => format!(
            "the statement of '{}'",
            oxilean_parse::lean_name::to_lean_string(n)
        ),
        None => "the statement of this example".to_string(),
    };
    Limit::new(
        LimitKind::KernelRejected,
        format!(
            "OxiLean could not check {who}: its kernel rejected the type the legacy elaborator \
             built ({}), so no goal is shown for its proof. Lean may accept this declaration.",
            kernel_reason(err)
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_universe_reason_needs_the_kernel_s_evidence() {
        let other = |t: &str| kernel_reason(&KernelError::Other(t.to_string()));
        assert_eq!(
            other("universe parameter count mismatch for Prod.mk: expected 2, got 0"),
            "the term gives `Prod.mk` 0 universe levels where it has 2 universe parameters"
        );
        assert_eq!(
            other("declaration f: undeclared universe parameter `u`"),
            "the term uses the universe parameter `u`, which the declaration does not declare"
        );
        assert_eq!(
            other("declaration f: duplicate universe parameter `u`"),
            "the declaration declares the universe parameter `u` twice"
        );
        assert!(
            other("declaration f: universe metavariable in kernel-checked declaration")
                .contains("did not determine")
        );
        // The word alone is no evidence (the old rule fired on any text with "universe").
        for t in [
            "the universe of discourse",
            "universe error: something",
            "universe parameter count mismatch for X: expected two",
        ] {
            assert_eq!(
                other(t),
                "the term is not well formed for OxiLean's kernel",
                "{t}"
            );
        }
    }
}
