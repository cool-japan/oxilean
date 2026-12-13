//! **The macro scope context of a command** (step S4b, entry 4): the context name the
//! quotations of a command's expansions use (`quotContext`), as Lean 4.37 sets it.
//!
//! `elabCommandTopLevel` (`Lean/Elab/Command.lean`, lines 925-930) calls
//! `withInitQuotContext (ss?.map (hash ·.toString.trimAscii.copy))` with `ss?` the command's
//! source text without its leading and trailing whitespace (`getSubstring? false false`), and
//! `withInitQuotContext` (lines 894-912) takes `idx := hint.toUInt32.toNat`, increments it while
//! `<main module>.<idx>._hygCtx` is in `usedQuotCtxts`, records the name and runs the command
//! with that context and `nextMacroScope := firstFrontendMacroScope + 1` (= 2): the macro
//! scopes of a command do not depend on the elaboration of the commands before it (Note "Macro
//! Scope Representation", `Init/Prelude.lean`, lines 5750-5796).
//!
//! `hash` of a `String` is `lean_string_hash` of Lean's runtime: `hash_str(size, bytes, 11)`,
//! MurmurHash64A with the seed 11 ([`lean_string_hash`]; checked against real Lean by the
//! context names it declared for two macro uses, `tests/frontend_macro_terms_lean.rs`).
//!
//! **The scope numbers** (step S4d, entry 1): `withInitQuotContext` starts every top-level
//! command with `nextMacroScope := 2` and restores the counter when the command ends; inside
//! it every `elabCommand` call takes one scope (`withFreshMacroScope`, line 780; null nodes,
//! the lists of commands a quotation makes, included) and `expandMacroImpl?` one for every
//! macro entry it tries, newest first, the one that expands included (`Lean/Elab/Util.lean`,
//! lines 160-170: a thrown `unsupportedSyntax` keeps the step). The quotations of an expansion
//! use the scope of the entry that ran: 3 for a command macro used as a command of the file
//! (2 for `elabCommand`, 3 for the macro), Lean's `_hyg.5` for a macro whose expansion is
//! another macro's use, `_hyg.11` under `open X in` (the probes of the S4b review: `in` 2, its
//! macro `expandInCmd` 3, the null node 4, `section` 5, `open` 6, `end_local_scope` 7, the
//! command 8, its macro 9, the inner command 10, its macro 11). The tracker tells the steps
//! (`env::ElabStep`), the driver counts them; the macro entries of a toolchain kind come from
//! `data/core.cmdkinds.jsonl` (`declaration`: `expandDefContract`, then
//! `expandNamespacedDeclaration`). An elaborator the port follows takes no scope
//! ([`elaborator_takes_no_scope`]); after any other elaborator (a leaf: its scopes are its own
//! code's) the counter is unknown ([`UNKNOWN_SCOPE`]) for the rest of the command, and a
//! command that would register a kind or declare a name with that unknown scope is the named
//! gap `MacroScopeUnknown`.
//!
//! `addMacroScopeIfLocal` (`Lean/Elab/Syntax.lean`, line 406) is not called anywhere in Lean
//! 4.37 (a `local` syntax's kind is a private name, `mkPrivateName`), and the hidden `initFn`
//! of `initialize` is not recorded by the port: neither needs a scope number.
//!
//! Not followed either: the contexts the declaration elaborators record with their declaration
//! names as hints (they take part in the increment of `idx` only when two 32-bit hashes collide).

use crate::name::Name;
use crate::syntax::Syntax;
use std::collections::BTreeSet;

/// `firstFrontendMacroScope` (`Init/Prelude.lean`, line 5670: `reservedMacroScope + 1`).
pub(crate) const FIRST_FRONTEND_MACRO_SCOPE: u64 = 1;

/// The counter's value once a step the port does not count has run: an expansion then gets
/// this scope, and a command that registers or declares a name carrying it is the named gap
/// `MacroScopeUnknown`.
pub(crate) const UNKNOWN_SCOPE: u64 = u64::MAX;

/// The elaborators the tracker follows that take no macro scope, by Lean's source:
/// `elabNamespace` (`addNamespace`, `Lean/Elab/BuiltinCommand.lean`, lines 104-107),
/// `elabSection` (109-121), `elabEndLocalScope` (123-125), `elabEnd` (240-270), `elabOpen`
/// (317-322: `elabOpenDecl`, `Lean/Elab/Open.lean`, takes none), `elabSetOption`
/// (`Lean/Elab/SetOption.lean`); checked by real Lean (`tests/frontend_macro_scopes_lean.rs`).
pub(crate) fn elaborator_takes_no_scope(kind: &Name) -> bool {
    const KINDS: [&str; 6] = [
        "Lean.Parser.Command.namespace",
        "Lean.Parser.Command.section",
        "Lean.Parser.Command.end",
        "Lean.Parser.Command.open",
        "Lean.Parser.Command.set_option",
        "Lean.Parser.Command.InternalSyntax.end_local_scope",
    ];
    KINDS.iter().any(|k| *kind == Name::dotted(k))
}

/// Whether `name` carries the scope [`UNKNOWN_SCOPE`].
pub(crate) fn has_unknown_scope(name: &Name) -> bool {
    name.has_macro_scopes() && name.extract_macro_scopes().scopes.contains(&UNKNOWN_SCOPE)
}

/// `lean_string_hash`: MurmurHash64A of the UTF-8 bytes with the seed 11 (Lean's runtime
/// `hash_str`).
pub(crate) fn lean_string_hash(s: &str) -> u64 {
    const M: u64 = 0xc6a4a7935bd1e995;
    const R: u32 = 47;
    let bytes = s.as_bytes();
    let len = bytes.len() as u64;
    let mut h: u64 = 11 ^ len.wrapping_mul(M);
    let (words, rest) = bytes.as_chunks::<8>();
    for word in words {
        let mut k = u64::from_le_bytes(*word);
        k = k.wrapping_mul(M);
        k ^= k >> R;
        k = k.wrapping_mul(M);
        h ^= k;
        h = h.wrapping_mul(M);
    }
    if !rest.is_empty() {
        for (i, b) in rest.iter().enumerate().rev() {
            h ^= u64::from(*b) << (8 * i);
        }
        h = h.wrapping_mul(M);
    }
    h ^= h >> R;
    h = h.wrapping_mul(M);
    h ^= h >> R;
    h
}

/// `withInitQuotContext` for a top-level command: the context name and the contexts used so far
/// with it, or `None` when the command has no source text (Lean then keeps the context it has).
pub(crate) fn init_quot_context(
    main_module: &Name,
    command: &Syntax,
    source: &str,
    used: &BTreeSet<u64>,
) -> Option<(Name, BTreeSet<u64>)> {
    let text = command.get_substring(false, false)?.text(source)?;
    let hint = lean_string_hash(text.trim_ascii());
    let mut idx = hint & u64::from(u32::MAX);
    while used.contains(&idx) {
        idx += 1;
    }
    let mut used = used.clone();
    used.insert(idx);
    let ctx = Name::mk_str(&Name::mk_num(main_module, idx), "_hygCtx");
    Some((ctx, used))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The context names real Lean declared `option` in for the two uses of the Aesop-shaped
    /// macro of `tests/fixtures/frontend/macro_terms/use/e_aesop.lean` (an `#eval` listing the
    /// constants, `handover/w11-s4b-work/macro/evidence/` of the corpus directory):
    /// `W11A.option._@.aesop_names.1139735675._hygCtx._hyg.3` and `….448242467._hygCtx._hyg.3`.
    #[test]
    fn hashes_equal_real_lean() {
        let first = "register_w11_check_option proofReconstruction\n    \"(w11) first.\"";
        let second = "register_w11_check_option script.steps\n    \"(w11) second.\"";
        assert_eq!(lean_string_hash(first) & u64::from(u32::MAX), 1139735675);
        assert_eq!(lean_string_hash(second) & u64::from(u32::MAX), 448242467);
        assert_eq!(lean_string_hash(first), 8244991269788384379);
    }
}
