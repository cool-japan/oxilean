//! What the tactic-block parser knows about individual tactics.
//!
//! The present parser has no tactic grammar table (Lean's tactic syntax is extensible, and the
//! engine port in `oxilean-syntax` will read it from Lean's own grammar). A tactic is therefore a
//! name followed by argument tokens up to the end of the tactic (see
//! `parser_impl/types/tactic_block.rs`), and the lists below name the tactics whose arguments
//! have more structure. They are explicit on purpose: a `=>` or a `|` inside a term (`fun x => …`,
//! `match … with | …`) must never be read as the start of a nested tactic, so only the tactics
//! listed here get nested sequences out of those tokens. The syntax each entry follows is the one
//! of Lean 4.37 (`Init/Tactics.lean`) or of Mathlib where Lean has none.

/// Tactics whose first argument is a term the term parser reads: `exact e`, `apply e`,
/// `refine e`, `show t`, `change t (at h)?`, `convert e (using n)?`; and `use`, `exists`,
/// `existsi`, whose arguments are terms separated by commas. (`calc` is not among them: its
/// steps are laid out by lines, which the token scan follows.)
pub(crate) const TERM_TACTICS: &[&str] = &[
    "exact",
    "apply",
    "refine",
    "refine'",
    "specialize",
    "show",
    "change",
    "convert",
    "exact_mod_cast",
    "apply_mod_cast",
    "absurd",
    "use",
    "use!",
    "exists",
    "existsi",
];

/// Tactics whose terms are separated by commas (`use a, b`).
pub(crate) const TERM_LIST_TACTICS: &[&str] = &["use", "use!", "exists", "existsi"];

/// Tactics whose arguments may contain a `,` at the top level (`use a, b`, `match a, b with`,
/// `cases a, b`, `generalize h : a = x, h' : b = y`, `constructorm* _ ∨ _, _ ∧ _`). For every
/// other tactic a `,` at the top level ends it (`⟨by simp, by ring⟩`).
pub(crate) const COMMA_TACTICS: &[&str] = &[
    "use",
    "use!",
    "exists",
    "existsi",
    "match",
    "generalize",
    "induction",
    "cases",
    "rcases",
    "obtain",
    "constructorm",
    "casesm",
    "cases_type",
    "interval_cases",
    "fin_cases",
];

/// Tactics whose arguments contain a `:` at the top level (`have h : p := …`, `cases h : e`,
/// `ext x : 2`, `by_cases h : p`, the steps of `calc`). For every other tactic a `:` at the top
/// level ends it (`(by simp : a = b)`).
pub(crate) const COLON_TACTICS: &[&str] = &[
    "have",
    "have'",
    "haveI",
    "let",
    "let'",
    "letI",
    "show",
    "suffices",
    "rsuffices",
    "replace",
    "obtain",
    "rcases",
    "rintro",
    "cases",
    "cases'",
    "induction",
    "induction'",
    "match",
    "by_cases",
    "by_contra",
    "by_contra!",
    "by_contra'",
    "set",
    "set!",
    "generalize",
    "ext",
    "ext1",
    "wlog",
    "tfae_have",
    "convert_to",
    "observe",
    "observe?",
    "lift",
    "choose",
    "refine_lift",
    "calc",
];

/// Tactics with alternatives `with | lhs => tacs`: `cases`, `induction`, `match`
/// (Lean's `inductionAlts` / `matchAlts` with a tactic right-hand side).
pub(crate) const ALT_TACTICS: &[&str] =
    &["cases", "induction", "match", "fun_induction", "fun_cases"];

/// Tactics whose arguments contain `|` patterns (`rcases h with a | b`): a `|` stays an argument
/// token even inside an alternative of `first`.
pub(crate) const PATTERN_BAR_TACTICS: &[&str] = &["rcases", "rintro", "obtain"];

/// Tactics that take `=> tacs` after their arguments (`conv => …`, `conv at h => …`,
/// `on_goal 2 => …`).
pub(crate) const ARROW_SEQ_TACTICS: &[&str] = &["conv", "conv_lhs", "conv_rhs", "on_goal"];

/// Tactics that take `in tacs` (`set_option opt val in tacs`, `open Foo in tacs`).
pub(crate) const IN_SEQ_TACTICS: &[&str] = &["set_option", "open"];

/// Tactics whose argument is a tactic sequence right after the name (`classical tacs`,
/// `focus tacs`, `with_reducible tacs`, `iterate n tacs`). `try`, `repeat`, `all_goals` and
/// `any_goals` have their own node kinds.
pub(crate) const PREFIX_SEQ_TACTICS: &[&str] = &[
    "focus",
    "classical",
    "with_reducible",
    "with_reducible_and_instances",
    "with_unfolding_all",
    "fail_if_success",
    "unhygienic",
    "stop",
    "iterate",
    "repeat'",
    "repeat1",
];

/// Identifiers of OxiLean's lexer that are reserved words in Lean's token table and so never
/// start a tactic or a term inside one (`rw [h] at h'`, `induction n using r`,
/// `induction n generalizing m`).
pub(crate) const RESERVED_WORDS: &[&str] = &["at", "using", "generalizing", "deriving"];

/// Whether `name` is in `list`.
pub(crate) fn listed(list: &[&str], name: &str) -> bool {
    list.contains(&name)
}
