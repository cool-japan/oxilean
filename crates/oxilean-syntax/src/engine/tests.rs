//! Unit tests of the engine's tables (the behaviour is tested against real Lean in
//! `tests/engine_oracle.rs`).

use super::functions::FUNCTION_IDS;
use super::table::{primitive_status, PrimitiveStatus, PRIMITIVES};
use super::{native_fn, EngineAlgebra};
use crate::grammar::{
    native_spec, NativeOrigin, ParamKind, ParserAlgebra, Value, NATIVES, NATIVE_FUNCTIONS,
    OMITTED_PRIMITIVES,
};
use crate::name::Name;
use crate::parser::{EmptyEnv, EngineGap, InputContext, Parser, ParserModuleContext, ParserState};
use crate::syntax::BytePos;
use crate::token::TokenTable;
use std::collections::BTreeSet;
use std::sync::Arc;

fn nm(text: &str) -> Name {
    Name::from_display(text).unwrap_or_else(|e| panic!("{text}: {e:?}"))
}

#[test]
fn the_table_has_the_81_primitives_once() {
    assert_eq!(PRIMITIVES.len(), 81);
    let names: BTreeSet<&str> = PRIMITIVES.iter().map(|(n, _)| *n).collect();
    assert_eq!(names.len(), 81, "a primitive is listed twice");
    let natives: BTreeSet<&str> = NATIVES
        .iter()
        .filter(|s| s.origin == NativeOrigin::Primitive)
        .map(|s| s.name)
        .chain(OMITTED_PRIMITIVES.iter().map(|(n, _)| *n))
        .collect();
    assert_eq!(names, natives);
    for (name, _) in OMITTED_PRIMITIVES {
        assert_eq!(primitive_status(name), Some(PrimitiveStatus::Omitted));
    }
}

/// The counts the documentation of [`super::table`] and of the engine module states: 76
/// implemented (`evalInsideQuot` joined in phase 3c; `parserOfStack`, `adaptCacheableContext`,
/// `withFn` in phase 3d), 2 not implemented (3e: `Command.versoCommentBody`,
/// `interpolatedStrNoAntiquot`), 3 omitted, none partial.
#[test]
fn the_table_counts_are_the_documented_ones() {
    let mut implemented = 0usize;
    let mut partial = 0usize;
    let mut omitted = 0usize;
    let mut open: Vec<(&str, &str)> = Vec::new();
    for (name, status) in PRIMITIVES {
        match status {
            PrimitiveStatus::Implemented { .. } => implemented += 1,
            PrimitiveStatus::Partial { .. } => partial += 1,
            PrimitiveStatus::NotImplemented { owner } => open.push((*name, owner.label())),
            PrimitiveStatus::Omitted => omitted += 1,
        }
    }
    assert_eq!((implemented, partial, omitted), (76, 0, 3));
    assert_eq!(
        open,
        vec![
            ("Lean.Parser.Command.versoCommentBody", "3e"),
            ("Lean.Parser.interpolatedStrNoAntiquot", "3e"),
        ]
    );
}

/// Phase 3d: the function values `withFn` takes as constants. The grammar's table
/// ([`crate::grammar::PARSER_FN_MAPS`]) and the engine's ([`super::fnmap::FN_MAP_IDS`]) are
/// equal; each id has a port and both algebras accept it as a `native` leaf. (That each is a
/// toolchain constant of type `ParserFn → ParserFn` is checked against real Lean's list by
/// `tests/engine_fn_types.rs`.)
#[test]
fn the_parser_fn_maps_are_ported() {
    use crate::grammar::{InfoAlgebra, PARSER_FN_MAPS};
    let ours: BTreeSet<&str> = super::fnmap::FN_MAP_IDS.iter().copied().collect();
    let grammar: BTreeSet<&str> = PARSER_FN_MAPS.iter().map(|f| f.id).collect();
    assert_eq!(ours, grammar);
    assert_eq!(
        ours.len(),
        super::fnmap::FN_MAP_IDS.len(),
        "an id is listed twice"
    );
    for id in super::fnmap::FN_MAP_IDS {
        assert!(super::fnmap::parser_fn_map(id).is_some(), "{id}");
        assert!(EngineAlgebra.has_native_fn(id), "{id}");
        assert!(InfoAlgebra.has_native_fn(id), "{id}");
    }
    // A function value of another type is not a `ParserFn → ParserFn`.
    let atomic = Value::NativeFn(Arc::from("Lean.Parser.atomicFn"));
    let inert = || Value::Parser(Parser::from_fn(|_, s| s.mk_error("inert")));
    assert!(native_fn(&nm("Lean.Parser.withFn"), &[atomic.clone(), inert()]).is_ok());
    let other = Value::NativeFn(Arc::from("Char.isWhitespace"));
    assert!(matches!(
        native_fn(&nm("Lean.Parser.withFn"), &[other, inert()]),
        Err(crate::grammar::CompileError::UnknownNative(id)) if id == "Char.isWhitespace"
    ));
    // `adaptCacheableContext` in data: no toolchain constant has the type
    // `CacheableParserContext → CacheableParserContext`, so no function value has a port.
    assert!(matches!(
        native_fn(&nm("Lean.Parser.adaptCacheableContext"), &[atomic, inert()]),
        Err(crate::grammar::CompileError::UnknownNative(id)) if id == "Lean.Parser.atomicFn"
    ));
}

/// Phase 3d: a toolchain constant of type `ParserFn → ParserFn` without a port
/// ([`crate::grammar::PARSER_FN_MAPS_UNPORTED`], phase 3e) is accepted by both algebras, and
/// `withFn f p` with it keeps `p`'s information and records the gap named `f` (the
/// not-implemented outcome); the two tables are disjoint.
#[test]
fn with_fn_of_an_unported_constant_is_its_named_gap() {
    use crate::grammar::{InfoAlgebra, PARSER_FN_MAPS, PARSER_FN_MAPS_UNPORTED};
    let ported: BTreeSet<&str> = PARSER_FN_MAPS.iter().map(|f| f.id).collect();
    for f in PARSER_FN_MAPS_UNPORTED {
        assert!(!ported.contains(f.id), "{} is in both tables", f.id);
        assert!(super::fnmap::parser_fn_map(f.id).is_none(), "{}", f.id);
        assert!(EngineAlgebra.has_native_fn(f.id), "{}", f.id);
        assert!(InfoAlgebra.has_native_fn(f.id), "{}", f.id);
        let value = Value::NativeFn(Arc::from(f.id));
        let inert = Value::Parser(Parser::from_fn(|_, s| s.mk_error("inert")));
        let g = native_fn(&nm("Lean.Parser.withFn"), &[value, inert])
            .unwrap_or_else(|e| panic!("{}: {e}", f.id));
        let s = run(&g);
        assert_eq!(s.gap, Some(EngineGap::NotImplemented(nm(f.id))), "{}", f.id);
    }
}

/// GK-11 (the W9 gatekeeper's decision): a lambda of a record (`<record>#<k>`, code the dump does
/// not carry) as the function of `withFn` / `adaptCacheableContext`, or as the predicate of
/// another native, compiles (both algebras accept the leaf), keeps the information the native
/// has without it, and its run records the named gap of the lambda's id. A constant id in none
/// of the tables is still `UnknownNative`.
#[test]
fn a_record_lambda_is_its_named_gap() {
    use crate::grammar::{native_info, CompileError, InfoAlgebra};
    let inner = || Value::Parser(Parser::from_fn(|_, s| s.mk_error("inert")));
    let ident_info = || match native_info::<crate::parser::ParserInfo>(
        &nm("Lean.Parser.identNoAntiquot"),
        &[],
    ) {
        Ok(info) => info,
        Err(e) => panic!("identNoAntiquot: {e}"),
    };
    let p = || {
        let i: Value<Parser> = inner();
        match i {
            Value::Parser(q) => Value::Parser(Parser::new(ident_info(), q.func)),
            _ => unreachable!(),
        }
    };
    for id in ["Lean.Parser.someParser#0", "w9.pd#12"] {
        assert!(crate::grammar::is_record_lambda(id), "{id}");
        assert!(EngineAlgebra.has_native_fn(id), "{id}");
        assert!(InfoAlgebra.has_native_fn(id), "{id}");
        let lambda = Value::NativeFn(Arc::from(id));
        for native in ["Lean.Parser.withFn", "Lean.Parser.adaptCacheableContext"] {
            let compiled = EngineAlgebra
                .apply_native(&nm(native), &[lambda.clone(), p()])
                .unwrap_or_else(|e| panic!("{native} {id}: {e}"));
            let Value::Parser(compiled) = compiled else {
                panic!("{native} {id}: not a parser");
            };
            assert_eq!(
                format!("{:?}", compiled.info),
                format!("{:?}", ident_info()),
                "{native} {id}: p's information"
            );
            let s = run(&compiled.func);
            assert_eq!(
                s.gap,
                Some(EngineGap::NotImplemented(super::algebra::lambda_gap_name(
                    id
                ))),
                "{native} {id}"
            );
        }
        // A predicate lambda (`skipUntil`'s `Char → Bool`, `checkStackTop`'s `Syntax → Bool`).
        let closure = Value::NativeClosure(Arc::from(id), Arc::from(vec![Value::Nat(1)]));
        for (native, args) in [
            (
                "_private.Lean.Parser.Command.0.Lean.Parser.Command.skipUntil",
                vec![lambda.clone()],
            ),
            (
                "Lean.Parser.checkStackTop",
                vec![closure.clone(), Value::Str(Arc::from("msg"))],
            ),
        ] {
            let f = native_fn(&nm(native), &args).unwrap_or_else(|e| panic!("{native}: {e}"));
            let s = run(&f);
            assert_eq!(
                s.gap,
                Some(EngineGap::NotImplemented(super::algebra::lambda_gap_name(
                    id
                ))),
                "{native} {id}"
            );
        }
    }
    // A ported lambda keeps its function; an unknown constant stays a compile error.
    assert!(super::algebra::unported_lambda(&[Value::NativeFn(Arc::from(
        "Lean.Parser.Command.declId#0"
    ))])
    .is_none());
    for id in ["Lean.Parser.someConstant", "x#", "#0", "x#1a"] {
        assert!(!crate::grammar::is_record_lambda(id), "{id}");
        assert!(!EngineAlgebra.has_native_fn(id), "{id}");
        let constant = Value::NativeFn(Arc::from(id));
        for native in ["Lean.Parser.withFn", "Lean.Parser.adaptCacheableContext"] {
            assert!(
                matches!(
                    native_fn(&nm(native), &[constant.clone(), inner()]),
                    Err(CompileError::UnknownNative(got)) if got == id
                ),
                "{native} {id}"
            );
        }
    }
}

#[test]
fn the_function_table_is_the_dump_s() {
    let ours: BTreeSet<&str> = FUNCTION_IDS.iter().copied().collect();
    let dump: BTreeSet<&str> = NATIVE_FUNCTIONS.iter().map(|f| f.id).collect();
    assert_eq!(ours, dump);
    for id in FUNCTION_IDS {
        assert!(EngineAlgebra.has_native_fn(id), "{id}");
    }
}

/// A value of each parameter kind for applying a native in isolation.
fn sample(kind: ParamKind, name: &str) -> Value<Parser> {
    match kind {
        // A parser that fails without consuming: repetition over it ends (a parser that
        // succeeds without consuming makes `sepBy` loop, in Lean as here).
        ParamKind::Parser => Value::Parser(Parser::from_fn(|_, s| s.mk_error("inert"))),
        ParamKind::Str => Value::Str(Arc::from("x")),
        ParamKind::Nat => Value::Nat(0),
        ParamKind::Int => Value::Int(1),
        ParamKind::Bool => Value::Bool(false),
        ParamKind::Char => Value::Char('x'),
        ParamKind::Name => Value::Name(Name::dotted("k")),
        ParamKind::Strs => Value::Strs(Arc::from(vec![Arc::from("x")])),
        ParamKind::Mapping => Value::Str(Arc::from("no mapping")),
        ParamKind::Function => match name {
            "Lean.Parser.checkStackTop" => Value::NativeFn(Arc::from("Lean.Parser.Term.isIdent")),
            "Lean.Parser.withResultOf" => Value::NativeFn(Arc::from("Lean.Parser.many1Unbox#0")),
            "_private.Lean.Parser.Command.0.Lean.Parser.Command.skipUntil" => {
                Value::NativeFn(Arc::from("Char.isWhitespace"))
            }
            "Lean.Parser.withFn" => Value::NativeFn(Arc::from("Lean.Parser.atomicFn")),
            "Lean.Parser.recover'" => {
                let p = Parser::from_fn(|_, _| {});
                Value::Fn(Arc::new(move |_| Ok(Value::Parser(p.clone()))))
            }
            _ => Value::NativeFn(Arc::from("Char.isWhitespace")),
        },
    }
}

fn run(p: &crate::parser::ParserFn) -> ParserState {
    let input = InputContext::new("x", "<input>");
    let mut s = ParserState::new("x", BytePos::ZERO);
    crate::parser::run_parser_fn(
        p,
        input,
        ParserModuleContext::new(Arc::new(EmptyEnv)),
        TokenTable::default(),
        &mut s,
    );
    s
}

fn run_on(p: &crate::parser::ParserFn, text: &str) -> ParserState {
    let input = InputContext::new(text, "<input>");
    let mut s = ParserState::new(text, BytePos::ZERO);
    let mut tokens = TokenTable::default();
    for tk in ["x", "%", "$", "_", "(", ")"] {
        tokens.insert(tk);
    }
    crate::parser::run_parser_fn(
        p,
        input,
        ParserModuleContext::new(Arc::new(EmptyEnv)),
        tokens,
        &mut s,
    );
    s
}

/// The gatekeeper's fixes GK-1 and GK-2 of wave W9: the antiquotation of `fieldIdx`
/// (`mkAntiquot`) and the expression of a token antiquotation (`antiquotExpr`) are `def` records
/// of the toolchain, asked for from the environment of the run. An environment that cannot
/// evaluate the toolchain's definitions ([`EmptyEnv`]) answers with the named gap of the
/// definition, only on the inputs that reach it.
#[test]
fn toolchain_definitions_are_named_gaps_without_the_toolchain() {
    let field_idx =
        native_fn(&nm("Lean.Parser.fieldIdx"), &[]).unwrap_or_else(|e| panic!("fieldIdx: {e}"));
    let s = run_on(&field_idx, "$f");
    assert_eq!(
        s.gap,
        Some(EngineGap::NotImplemented(nm("Lean.Parser.mkAntiquot")))
    );
    let s = run_on(&field_idx, "12");
    assert_eq!(s.gap, None);
    assert!(!s.has_error());
    let token = super::choice::token_with_antiquot_fn(super::tokens::symbol_no_antiquot_fn("x"));
    let s = run_on(&token, "x%$y");
    assert_eq!(
        s.gap,
        Some(EngineGap::NotImplemented(nm("Lean.Parser.antiquotExpr")))
    );
    let s = run_on(&token, "x y");
    assert_eq!(s.gap, None);
}

/// Every primitive the table calls implemented has a function that does not record a gap when
/// applied to inert arguments; every one it calls not implemented records a gap with its own
/// name. No silent default.
#[test]
fn the_table_says_what_the_functions_do() {
    for (name, status) in PRIMITIVES {
        let Some(spec) = native_spec(&nm(name)) else {
            assert_eq!(*status, PrimitiveStatus::Omitted, "{name}");
            continue;
        };
        let args: Vec<Value<Parser>> = spec.params.iter().map(|p| sample(p.kind, name)).collect();
        let f = if *name == "Lean.Parser.adaptCacheableContext" {
            // No function value of the grammar can reach it (`the_parser_fn_maps_are_ported`):
            // the combinator itself, with a function of Rust.
            let p = Parser::from_fn(|_, s| s.mk_error("inert"));
            super::fnmap::adapt_cacheable_context(Clone::clone, p).func
        } else {
            native_fn(&nm(name), &args).unwrap_or_else(|e| panic!("{name}: {e}"))
        };
        let s = run(&f);
        match status {
            PrimitiveStatus::Implemented { .. } => assert_eq!(s.gap, None, "{name}"),
            PrimitiveStatus::Partial { .. } => assert!(s.gap.is_some(), "{name}"),
            PrimitiveStatus::NotImplemented { .. } => {
                assert_eq!(s.gap, Some(EngineGap::NotImplemented(nm(name))), "{name}")
            }
            PrimitiveStatus::Omitted => panic!("{name} has a native spec"),
        }
    }
}

/// Every hand-written parser of `opaque.tsv` but those of [`super::table::OPAQUE_IMPLEMENTED`]
/// is not implemented and says so by name; those never record a gap of their own name.
#[test]
fn opaque_natives_are_named_gaps() {
    let implemented = |name: &str| {
        super::table::OPAQUE_IMPLEMENTED
            .iter()
            .any(|(n, _)| *n == name)
    };
    for spec in NATIVES.iter().filter(|s| s.origin == NativeOrigin::Opaque) {
        if spec.params.iter().any(|p| p.kind == ParamKind::Mapping) {
            continue;
        }
        let args: Vec<Value<Parser>> = spec
            .params
            .iter()
            .map(|p| sample(p.kind, spec.name))
            .collect();
        let f = native_fn(&nm(spec.name), &args).unwrap_or_else(|e| panic!("{}: {e}", spec.name));
        let s = run(&f);
        if implemented(spec.name) {
            assert_ne!(
                s.gap,
                Some(EngineGap::NotImplemented(nm(spec.name))),
                "{}",
                spec.name
            );
        } else {
            assert_eq!(
                s.gap,
                Some(EngineGap::NotImplemented(nm(spec.name))),
                "{}",
                spec.name
            );
        }
    }
}

/// Constants evaluated by several threads at once give what one thread gets (a thread that
/// met a constant another thread was evaluating used to take it for a cycle and store the
/// error for good; found by the parallel fault tests of `tests/engine_faults.rs`).
#[test]
fn constants_evaluate_the_same_from_several_threads() {
    use crate::grammar::{embedded, Compiler, GrammarCompiler};
    let names = [
        "Lean.Parser.numLit",
        "Lean.Parser.symbol",
        "Lean.Parser.ident",
        "Lean.Parser.many",
        "Lean.Parser.sepBy",
        "Lean.Parser.Command.declId",
        "Lean.Parser.optional",
    ];
    for _ in 0..4 {
        let grammar = match embedded::core_grammar() {
            Ok(g) => Arc::new(g),
            Err(e) => panic!("the shipped grammar loads: {e:?}"),
        };
        let compiler = Compiler::new(EngineAlgebra, grammar);
        let handles: Vec<_> = (0..8)
            .map(|i| {
                let compiler = compiler.clone();
                std::thread::spawn(move || {
                    let mut errors = Vec::new();
                    for k in 0..names.len() {
                        let name = names[(i + k) % names.len()];
                        if let Err(e) = compiler.eval_const(&nm(name)) {
                            errors.push(format!("{name}: {e}"));
                        }
                    }
                    errors
                })
            })
            .collect();
        for h in handles {
            let errors = h.join().unwrap_or_else(|_| panic!("a thread panicked"));
            assert!(errors.is_empty(), "{errors:?}");
        }
    }
}
