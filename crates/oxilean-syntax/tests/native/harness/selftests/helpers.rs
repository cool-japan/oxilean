//! Tests of the helpers in the case language (S0c2; included by `tests/native_harness.rs`
//! only): a Lean function that is no constant of the grammar data is found through the
//! registry's helper table. The helpers here belong to a test family declared in this file, not
//! to the crate.

use super::super::harness::expr::{
    eval_text, helper, hiding_families, resolve_name, with_families, EvalError,
};
use super::super::harness::oracle::{outcome, token_table, Outcome};
use oxilean_syntax::grammar::{CompileError, Value};
use oxilean_syntax::name::Name;
use oxilean_syntax::native::registry::{fn_value, Family, FnArgs, HelperDef};
use oxilean_syntax::parser::{Parser, ParserContext, ParserState};
use oxilean_syntax::syntax::{SourceInfo, Span, Syntax};
use std::sync::Arc;

/// The self-check case that names `Lean.Doc.Parser.textFn` (a function of
/// `Lean/DocString/Parser.lean` that is no grammar constant): real Lean's line for it is in the
/// self-check's `cases.out` (`ok` at 3, the node `Inline.text (versoText "ab ")`).
const TEXT_CASE: &str = "x-verso-inline-ctxt-all";

/// **A stand-in for this one input, not a port of `textFn`**: it requires the structure
/// argument the case gives (the field `allowNewlines := false` arrives as a Boolean), reads up
/// to the first `*` or line feed and builds `Inline.text (versoText "<text>")`. It exists to show
/// the whole path of a helper: found by name, built from the case's arguments, run, and its
/// line compared with real Lean's like any other case.
fn text_fn(a: &FnArgs<'_>) -> Result<Value<Parser>, CompileError> {
    let allow_newlines = match a.field(0, "allowNewlines")? {
        Some(v) => v.as_bool()?,
        None => true,
    };
    Ok(fn_value(Arc::new(
        move |c: &ParserContext, s: &mut ParserState| {
            let (start, ini) = (s.pos, s.stack_size());
            while !c.input.at_end(s.pos) {
                let ch = c.input.get(s.pos);
                if ch == '*' || (ch == '\n' && !allow_newlines) {
                    break;
                }
                let next = c.input.next(s.pos);
                s.set_pos(next);
            }
            let info = SourceInfo::Original {
                leading: Span::empty_at(start),
                pos: start,
                trailing: Span::empty_at(s.pos),
                end_pos: s.pos,
            };
            let text = c.input.extract(start, s.pos).to_owned();
            s.push_syntax(Syntax::atom(info, &text));
            s.mk_node(Name::dotted("Lean.Doc.Parser.versoText"), ini);
            s.mk_node(Name::dotted("Lean.Doc.Parser.Inline.text"), ini);
        },
    )))
}

/// `Lean.Doc.Parser.skipFn` (`Lean/DocString/Parser.lean:56`, `fun _ s => s`): the case names
/// it as the value of the field `tail`, so it needs a declaration too (every function a case
/// names does).
fn skip_fn(_: &FnArgs<'_>) -> Result<Value<Parser>, CompileError> {
    Ok(fn_value(Arc::new(
        |_: &ParserContext, _: &mut ParserState| {},
    )))
}

/// A helper under a mangled private name: the parser it is applied to, twice.
fn twice(a: &FnArgs<'_>) -> Result<Value<Parser>, CompileError> {
    let p = a.p(0)?;
    Ok(fn_value(Arc::new(
        move |c: &ParserContext, s: &mut ParserState| {
            p(c, s);
            if !s.has_error() {
                p(c, s);
            }
        },
    )))
}

const PRIVATE_TWICE: &str = "_private.Test.Helpers.0.Test.Helpers.twiceFn";

static WITH_HELPERS: Family = Family {
    name: "test",
    natives: &[],
    fn_maps: &[],
    helpers: &[
        HelperDef {
            name: "Lean.Doc.Parser.textFn",
            lean: "Lean/DocString/Parser.lean:1235",
            build: text_fn,
        },
        HelperDef {
            name: "Lean.Doc.Parser.skipFn",
            lean: "Lean/DocString/Parser.lean:56",
            build: skip_fn,
        },
        HelperDef {
            name: PRIVATE_TWICE,
            lean: "Test/Helpers.lean:1",
            build: twice,
        },
    ],
};

/// The family with `textFn` alone: the case still names `skipFn`, which has no port then.
static WITH_TEXT_ALONE: Family = Family {
    name: "test",
    natives: &[],
    fn_maps: &[],
    helpers: &[HelperDef {
        name: "Lean.Doc.Parser.textFn",
        lean: "Lean/DocString/Parser.lean:1235",
        build: text_fn,
    }],
};

/// The same family with the helper taken out of the list.
static WITHOUT_HELPERS: Family = Family {
    name: "test",
    natives: &[],
    fn_maps: &[],
    helpers: &[],
};

fn text_case_outcome() -> Outcome {
    let cases = super::super::selfcheck_cases();
    let case = cases
        .iter()
        .find(|c| c.id == TEXT_CASE)
        .unwrap_or_else(|| panic!("no self-check case {TEXT_CASE}"));
    let answers = super::super::selfcheck_answers();
    let tokens = token_table(
        answers
            .tokens
            .as_ref()
            .unwrap_or_else(|| panic!("the self-check has a T line"))
            .iter()
            .map(String::as_str),
    );
    outcome(case, &tokens, &answers)
}

/// Expected, written before the first run: with the helper declared, the case that names
/// `Lean.Doc.Parser.textFn` is an ordinary case (its line is compared with real Lean's and is
/// identical); with the helper taken out of the list, and with no extra family at all, the same
/// case is "no port" again, named by the constant as the case writes it.
///
/// Since the merge of the native family `verso` (2026-12-08), which declares `textFn` and
/// `skipFn` itself, "no family declares it" is a state the test sets up: the claims above run
/// with the family `verso` hidden on the thread ([`hiding_families`]); outside the hide the case
/// is identical to real Lean through Verso's own port (expectation written in the progress log of
/// w10-m-verso-rest before the run).
#[test]
fn a_declared_helper_makes_its_case_an_ordinary_case() {
    let unported = Outcome::Unported("Lean.Doc.Parser.textFn".to_owned());
    hiding_families(&["verso"], || {
        assert_eq!(text_case_outcome(), unported, "no test family");
        assert_eq!(
            with_families(&[&WITH_HELPERS], text_case_outcome),
            Outcome::Identical
        );
        assert_eq!(
            with_families(&[&WITHOUT_HELPERS], text_case_outcome),
            unported
        );
        // Found on the first run (the expectation above was written for `textFn` alone): the
        // case also names `Lean.Doc.Parser.skipFn` (its field `tail`), and with `textFn` alone
        // declared it is "no port" under that name: every function a case names needs its
        // declaration.
        assert_eq!(
            with_families(&[&WITH_TEXT_ALONE], text_case_outcome),
            Outcome::Unported("Lean.Doc.Parser.skipFn".to_owned())
        );
        // The thread's extra families are gone after the call.
        assert_eq!(text_case_outcome(), unported, "after with_families");
        assert!(helper("Lean.Doc.Parser.textFn").is_none());
    });
    // The hidden family is back after the call: Verso's own port gives real Lean's line.
    assert!(helper("Lean.Doc.Parser.textFn").is_some());
    assert_eq!(text_case_outcome(), Outcome::Identical, "the family verso");
}

/// Expected, written before the first run: a helper under a mangled private name resolves to
/// that name and applies to its argument; a bare helper that needs an argument is the builder's
/// error (not "no port"); a name that is a helper and also something the compiler answers for
/// is an error naming both; two helpers that an identifier can both mean under
/// `open Lean Parser` are an ambiguity.
#[test]
fn helpers_resolve_like_constants() {
    let compiler = crate::engine::oracle::compiler();
    with_families(&[&WITH_HELPERS], || {
        assert_eq!(
            resolve_name(compiler, PRIVATE_TWICE),
            Ok(Some(PRIVATE_TWICE.to_owned()))
        );
        assert_eq!(
            resolve_name(compiler, "Doc.Parser.textFn"),
            Ok(Some("Lean.Doc.Parser.textFn".to_owned()))
        );
        let applied = eval_text(compiler, &format!("{PRIVATE_TWICE} ident"));
        assert!(matches!(applied, Ok(Value::Parser(_))), "{applied:?}");
        // Inside a special form of the engine too.
        let inside = eval_text(
            compiler,
            &format!("adaptCacheableContext (ctxPrec 0) ({PRIVATE_TWICE} ident)"),
        );
        assert!(matches!(inside, Ok(Value::Parser(_))), "{inside:?}");
        let bare = eval_text(compiler, PRIVATE_TWICE);
        assert!(
            matches!(&bare, Err(EvalError::Other(e)) if e.contains(PRIVATE_TWICE)),
            "{bare:?}"
        );
    });
    // Without the family the private name has no port.
    assert_eq!(
        eval_text(compiler, &format!("{PRIVATE_TWICE} ident")).err(),
        Some(EvalError::NoPort(PRIVATE_TWICE.to_owned()))
    );

    static CLASH: Family = Family {
        name: "test",
        natives: &[],
        fn_maps: &[],
        helpers: &[
            // Also a record of the grammar data.
            HelperDef {
                name: "Lean.Parser.ident",
                lean: "Test.lean:1",
                build: twice,
            },
            // `sameFn` under `open Lean Parser`: both exist.
            HelperDef {
                name: "Lean.sameFn",
                lean: "Test.lean:2",
                build: twice,
            },
            HelperDef {
                name: "Lean.Parser.sameFn",
                lean: "Test.lean:3",
                build: twice,
            },
        ],
    };
    with_families(&[&CLASH], || {
        let both = resolve_name(compiler, "ident").err().unwrap_or_default();
        assert!(both.contains("two answers for one name"), "{both}");
        let ambiguous = resolve_name(compiler, "sameFn").err().unwrap_or_default();
        assert!(ambiguous.contains("ambiguous"), "{ambiguous}");
        assert_eq!(
            resolve_name(compiler, "Lean.sameFn"),
            Ok(Some("Lean.sameFn".to_owned()))
        );
    });
}

/// Expected, written before the first run (progress log of w10-m-verso-rest): hiding a name
/// that is no family of the registry is a panic, not a hide of nothing.
#[test]
#[should_panic(expected = "is no family of the registry")]
fn hiding_an_unknown_family_is_refused() {
    hiding_families(&["no-such-family"], || ());
}
