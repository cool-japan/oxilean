//! **Every value position of the parser evaluator, shown accepted by Lean's elaborator, else a
//! named gap** (step S4r).
//!
//! # What Lean does with a definition it cannot elaborate
//!
//! 1. An elaboration error inside a term does not stop the definition: the elaborator of the
//!    failing term logs the exception and puts a synthetic `sorry` of the expected type in its
//!    place (`exceptionToSorry`, `Lean/Elab/Term/TermElabM.lean` line 1392, called at lines
//!    1699, 1704 and 2014 by `elabTermEnsuringType` and the application elaborator). A
//!    mismatch at an argument is `throwAppTypeMismatch` (`Lean/Meta/Check.lean` line 255);
//!    a numeral at a type without `OfNat` is the failed instance problem `OfNat T n`. The
//!    definition is added with `sorryAx` in its value and compiled.
//! 2. The compiler marks every IR declaration that calls `sorryAx`, or calls a declaration so
//!    marked, with `sorryDep?` (`Lean/Compiler/IR/Sorry.lean` lines 22-81,
//!    `updateSorryDep`); the interpreter reads the mark through `lean_decl_get_sorry_dep`
//!    (`Lean/Compiler/IR/CompilerM.lean` line 221) and refuses to run such code ("cannot
//!    evaluate code because 'g' uses 'sorry' and/or contains errors", the C++ interpreter, not
//!    in the shipped sources).
//! 3. A `syntax` (and every other syntax-defining command, and a parser attribute) evaluates
//!    the parser constants it names: `mkParserOfConstantUnsafe` (`Lean/Parser/Extension.lean`
//!    lines 268-290) calls `env.evalConst Parser` (or `ParserDescr`) on the constant.
//!
//! So whether a later use of a definition with an error registers anything depends on whether
//! the `sorry` survives the compiler's passes into the IR of what is evaluated. It does not
//! always: an argument the callee never uses is removed with its `sorry` (the reduced-arity
//! copy `f._redArg`, `Lean/Compiler/LCNF/ReduceArity.lean` line 172). Real Lean shows both
//! sides: `pl_lit_user` (`fW 5`, `fW "abc"` at an unused parameter of a user type: errors,
//! "declaration uses `sorry`", and the syntax naming the definition registers and parses),
//! `pl_val_pu` (`checkPrec w` with `w : W` inside `h`: "cannot evaluate code because
//! 'h._redArg' uses 'sorry'", the syntax registers nothing). The port does not run Lean's
//! compiler, so **after an elaboration error neither "registers" nor "registers nothing" is
//! certain**: the only sound decision is a named gap. The evaluator therefore takes an
//! argument only where it can **show** that Lean's elaborator accepts it without an error, and
//! otherwise stops with "not implemented" (`HandlerError::NotImplemented`), never with a
//! claimed rejection at a position. Where the evaluator does show an error (an unknown
//! identifier, an unknown or ambiguous constant: `HandlerError::Elab`, the outcome
//! `ElabError` with Lean's message, which mode G and the handler tests pin), Lean still adds
//! the definition with `sorry`, and the same uncertainty holds for everything that evaluates
//! it: real Lean registers a parser attribute on `qA := leading_parser "zzqa " >> fW foo`, a
//! `syntax` naming `qU := fW foo`, a later attributed definition using `qU` and an
//! `attribute [term_parser]` command (`pl_val_err`: `fW (w : W) : Parser := ident`, the
//! `sorry` dropped), and nothing for `>> foo` at a used position. So the frontend makes that
//! outcome of a `declaration` command a gap too (instance 2 of the step; below).
//!
//! # Where the gap goes
//!
//! A definition whose evaluation stops this way is the outcome `NotImplemented` of its
//! `declaration` command: the frontend's state gap `CommandNotImplemented` from that command on
//! (decision O3: every later command carries the cause), so every decision that evaluates the
//! definition, and every one after it, is a gap. A module whose own run reaches the gap writes
//! the summary status `Partial` with that command and cause (`frontend::summary`), and every
//! importer reads it as `ImportedSummaryPartial`: the definition is never a known parser
//! constant anywhere. A `declaration` command whose outcome is `ElabError` (no section
//! variable in doubt) is the same gap, `CommandNotImplemented` with "a definition the port's
//! evaluation rejects", set by the frontend (`frontend::driver`, planted fault
//! `FrontendFault::ElabErrorDeclKnown`), so no consumer of the definition (an attribute of the
//! same command, an `attribute` command, a `syntax`, a later definition, an importer) is
//! decided after it; the evaluator's error stays among the command's messages, where Lean logs
//! one too (`exceptionToSorry` calls `logException`, `Lean/Elab/Term/TermElabM.lean` lines
//! 1392-1394), in the evaluator's own wording, not Lean's (`pl_val_err`: "unknown identifier
//! 'foo'" where Lean says "Unknown identifier \`foo\`").
//!
//! # The positions and what shows an argument accepted
//!
//! A position has a type: the printed type of the callee's parameter (`ParserSig` of the
//! toolchain from `data/core.signatures.jsonl`, of Mathlib and its packages from the dump's
//! `def` records, of the file from the parameter's written type, full names), `Nat` for the
//! precedences of `leading_parser` / `trailing_parser` (`leadingNode`, `trailingNode`), the
//! written type of a parameter for its default, and the domain of a local function for its
//! arguments. An argument is accepted when its type, computed by the evaluator, is the
//! position's type up to the reducible abbreviations Lean's source declares for the types the
//! positions use ([`ABBREVIATIONS`]): `Lean.SyntaxNodeKind := Lean.Name` (`Init/Prelude.lean`
//! line 5122), `Lean.Parser.Token := String` (`Lean/Parser/Types.lean` line 37),
//! `Lean.Parser.TrailingParser := Lean.Parser.Parser` (line 520). A type the evaluator could
//! not print (the empty string) is never equal to anything. No coercion is modelled at a data
//! position: an argument of another type is a gap even where a toolchain coercion would make
//! Lean accept it (the wide side). At a parser position the one coercion is `Coe String Parser`
//! (`Lean/Parser/Basic.lean` line 1837) of a string literal, which the walk already writes as
//! `symbol s`.
//!
//! | position | argument | its type |
//! |---|---|---|
//! | data parameter of a toolchain combinator (`checkPrec`, `symbol`, `nonReservedSymbol`, the precedences, `sepBy`'s separator and flag, every non-parser parameter of every signature) | string literal | `String` |
//! | | numeral | `Nat` only (an `OfNat T n` instance of another type is not shown) |
//! | | name literal, ``` ``x ```, `decl_name%` | `Lean.Name` |
//! | | `true`, `false`, `.c` | the constant's scalar value (`Bool` for the constructors) |
//! | | `[s, …]` of string literals | `List String` |
//! | | identifier of a parameter of the definition | its written type (printed) |
//! | | identifier of a variable of `fun` | its written type; none written: a gap (Lean's unification) |
//! | | identifier of a `let` | the value, at the same position |
//! | | identifier of a global scalar constant | the type of its value (`Nat`, `String`, `Lean.Name`, `Bool`) |
//! | | `(e)`, `` `x `` | as `e` |
//! | | anything else | a gap (as before) |
//! | data parameter of a user parser function (of the file or of an import) | the same | the same, against the parameter's printed type |
//! | mapping parameter (`isMappingType`) | identifier | a constant known as a character mapping value |
//! | | `.c` | `T.c` of the mapping type `T` |
//! | argument of an applied parameter or `fun` variable | parser term | when the local's written type shows a parser domain there |
//! | | data term | the rules above, against the domain |
//! | | otherwise | a gap |
//! | parser position | parameter, `fun` variable | a parser type with exactly as many domains as arguments given |
//!
//! Planted fault: `CommandFault::PdefValueTypeUnchecked` (frontend `ValueTypesUnchecked`)
//! accepts every argument, as before this step; `pl_val_*` turn red.

use crate::grammar::ExprTree;

/// The reducible abbreviations of the types the positions use, to what they unfold to (Lean's
/// source: `Init/Prelude.lean` line 5122, `Lean/Parser/Types.lean` lines 37 and 520).
pub const ABBREVIATIONS: [(&str, &str); 3] = [
    ("Lean.SyntaxNodeKind", "Lean.Name"),
    ("Lean.Parser.Token", "String"),
    ("Lean.Parser.TrailingParser", "Lean.Parser.Parser"),
];

/// The printed type with a reducible abbreviation of [`ABBREVIATIONS`] unfolded.
///
/// ```
/// use oxilean_syntax::command::pdef::accept::unfold;
/// assert_eq!(unfold("Lean.SyntaxNodeKind"), "Lean.Name");
/// assert_eq!(unfold("Nat"), "Nat");
/// ```
pub fn unfold(ty: &str) -> &str {
    let ty = ty.trim();
    ABBREVIATIONS
        .iter()
        .find(|(a, _)| *a == ty)
        .map_or(ty, |(_, b)| b)
}

/// Whether an argument of the printed type `arg` is shown accepted at a position of the printed
/// type `position`: equal after unfolding the abbreviations; an empty type (not printed) is
/// never accepted.
///
/// ```
/// use oxilean_syntax::command::pdef::accept::accepts;
/// assert!(accepts("Lean.Parser.Token", "String"));
/// assert!(!accepts("Nat", "W"));
/// assert!(!accepts("", ""));
/// ```
pub fn accepts(position: &str, arg: &str) -> bool {
    let (p, a) = (unfold(position), unfold(arg));
    !p.is_empty() && !a.is_empty() && p == a
}

/// Whether a printed type is a parser type (after the abbreviations).
///
/// ```
/// use oxilean_syntax::command::pdef::accept::is_parser_type;
/// assert!(is_parser_type("Lean.Parser.TrailingParser"));
/// assert!(!is_parser_type("Nat"));
/// ```
pub fn is_parser_type(ty: &str) -> bool {
    unfold(ty) == "Lean.Parser.Parser"
}

/// The type of a data leaf the walk writes (`litNode`): `None` for a leaf whose type the
/// evaluator does not know (a mapping value, a parameter, anything else).
///
/// ```
/// use oxilean_syntax::command::pdef::accept::leaf_type;
/// use oxilean_syntax::grammar::ExprTree;
/// assert_eq!(leaf_type(&ExprTree::Nat { v: 5, sym: None }), Some("Nat"));
/// ```
pub fn leaf_type(t: &ExprTree) -> Option<&'static str> {
    match t {
        ExprTree::Nat { .. } => Some("Nat"),
        ExprTree::Str { .. } => Some("String"),
        ExprTree::Name { .. } => Some("Lean.Name"),
        ExprTree::Bool { .. } => Some("Bool"),
        ExprTree::Strs { .. } => Some("List String"),
        _ => None,
    }
}

/// The domains and the result of a printed non-dependent arrow type `A → B → C` (split at the
/// arrows outside parentheses and brackets): `None` when a domain is a dependent binder
/// (`(x : A) → B`, printed with a colon) or the type is empty.
///
/// ```
/// use oxilean_syntax::command::pdef::accept::arrow_domains;
/// let (domains, result) = arrow_domains("Nat → Lean.Parser.Parser").expect("an arrow");
/// assert_eq!(domains, vec!["Nat".to_owned()]);
/// assert_eq!(result, "Lean.Parser.Parser");
/// ```
pub fn arrow_domains(ty: &str) -> Option<(Vec<String>, String)> {
    let ty = ty.trim();
    if ty.is_empty() {
        return None;
    }
    let mut parts: Vec<String> = Vec::new();
    let mut depth = 0i32;
    let mut cur = String::new();
    let mut rest = ty;
    while let Some(ch) = rest.chars().next() {
        if depth == 0 && rest.starts_with(" → ") {
            parts.push(cur.trim().to_owned());
            cur.clear();
            rest = &rest[" → ".len()..];
            continue;
        }
        match ch {
            '(' | '[' | '{' | '⦃' => depth += 1,
            ')' | ']' | '}' | '⦄' => depth -= 1,
            _ => {}
        }
        cur.push(ch);
        rest = &rest[ch.len_utf8()..];
    }
    parts.push(cur.trim().to_owned());
    if depth != 0 || parts.iter().any(|p| p.is_empty()) {
        return None;
    }
    let result = parts.pop()?;
    // A domain written as a binder (`(x : A)`, `{α : Type}`) is a dependent arrow.
    if parts
        .iter()
        .any(|d| d.starts_with(['(', '{', '[', '⦃']) && d.contains(" : "))
    {
        return None;
    }
    let domains = parts
        .into_iter()
        .map(|d| {
            d.strip_prefix('(')
                .and_then(|x| x.strip_suffix(')'))
                .map_or(d.clone(), str::to_owned)
        })
        .collect();
    Some((domains, result))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn abbreviations_unfold_and_empty_is_never_accepted() {
        assert!(accepts("Lean.SyntaxNodeKind", "Lean.Name"));
        assert!(accepts("Lean.Parser.Token", "String"));
        assert!(accepts("Nat", "Nat"));
        assert!(!accepts("Nat", "String"));
        assert!(!accepts("Nat", "W"));
        assert!(!accepts("Nat", "Bool"));
        assert!(!accepts("", ""));
        assert!(!accepts("Lean.Name", "String"));
        assert!(is_parser_type("Lean.Parser.TrailingParser"));
    }

    #[test]
    fn arrows_split_outside_parentheses() {
        let (d, r) = arrow_domains("Nat → (Nat → Lean.Parser.Parser) → Lean.Parser.Parser")
            .expect("an arrow");
        assert_eq!(
            d,
            vec!["Nat".to_owned(), "Nat → Lean.Parser.Parser".to_owned()]
        );
        assert_eq!(r, "Lean.Parser.Parser");
        let (d, r) = arrow_domains("Lean.Parser.Parser").expect("no arrow");
        assert!(d.is_empty());
        assert_eq!(r, "Lean.Parser.Parser");
        assert_eq!(arrow_domains(""), None);
        assert_eq!(arrow_domains("(x : Nat) → Lean.Parser.Parser"), None);
    }
}
