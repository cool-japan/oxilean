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
use crate::native::registry::{self, NativeDef, NativeFunc};
use crate::parser::{EmptyEnv, EngineGap, InputContext, Parser, ParserModuleContext, ParserState};
use crate::syntax::BytePos;
use crate::token::TokenTable;
use std::collections::BTreeSet;
use std::sync::Arc;

fn nm(text: &str) -> Name {
    Name::from_display(text).unwrap_or_else(|e| panic!("{text}: {e:?}"))
}

/// The 81 primitives once each: the table's rows are the primitives of the grammar's
/// [`NATIVES`], the registry's primitives and the omitted ones, which are disjoint
/// (`NATIVES(Primitive) + registry(Primitive) + OMITTED = 81`, decision N2.5).
#[test]
fn the_table_has_the_81_primitives_once() {
    assert_eq!(PRIMITIVES.len(), 81);
    let names: BTreeSet<&str> = PRIMITIVES.iter().map(|(n, _)| *n).collect();
    assert_eq!(names.len(), 81, "a primitive is listed twice");
    let grammar: Vec<&str> = NATIVES
        .iter()
        .filter(|s| s.origin == NativeOrigin::Primitive)
        .map(|s| s.name)
        .collect();
    let registry: Vec<&str> = registry::natives()
        .filter(|(_, d)| d.spec.origin == NativeOrigin::Primitive)
        .map(|(_, d)| d.spec.name)
        .collect();
    let omitted: Vec<&str> = OMITTED_PRIMITIVES.iter().map(|(n, _)| *n).collect();
    assert_eq!(grammar.len() + registry.len() + omitted.len(), 81);
    let natives: BTreeSet<&str> = grammar
        .iter()
        .chain(&registry)
        .chain(&omitted)
        .copied()
        .collect();
    assert_eq!(natives.len(), 81, "a primitive is declared twice");
    assert_eq!(names, natives);
    for (name, _) in OMITTED_PRIMITIVES {
        assert_eq!(primitive_status(name), Some(PrimitiveStatus::Omitted));
    }
}

/// The fixed shape of the table (decision N2.5, gate G-REG; no native track changes it): 74
/// implemented by the engine, 4 `Native` (`Command.commentBody`, `Command.docCommentOpen`,
/// `Command.versoCommentBody`, `interpolatedStrNoAntiquot`), 3 omitted, 0 `Partial` (the table's
/// status, not `NativeFunc::Partial`), 0 not implemented. Every registry native of origin
/// `Primitive` has a `Native` row naming its family, and every `Native` row has a registry
/// native of origin `Primitive` in that family (none is left in [`NATIVES`] since step S0a2).
#[test]
fn the_table_counts_are_the_documented_ones() {
    let mut implemented = 0usize;
    let mut native = Vec::new();
    let mut partial = 0usize;
    let mut not_implemented = 0usize;
    let mut omitted = 0usize;
    for (name, status) in PRIMITIVES {
        match status {
            PrimitiveStatus::Implemented { .. } => implemented += 1,
            PrimitiveStatus::Native { family } => native.push((*name, *family)),
            PrimitiveStatus::Partial { .. } => partial += 1,
            PrimitiveStatus::NotImplemented { .. } => not_implemented += 1,
            PrimitiveStatus::Omitted => omitted += 1,
        }
    }
    assert_eq!(
        (implemented, native.len(), omitted, partial, not_implemented),
        (74, 4, 3, 0, 0)
    );
    assert_eq!(
        native,
        vec![
            ("Lean.Parser.Command.commentBody", "comment"),
            ("Lean.Parser.Command.docCommentOpen", "comment"),
            ("Lean.Parser.Command.versoCommentBody", "verso"),
            ("Lean.Parser.interpolatedStrNoAntiquot", "interp"),
        ]
    );
    let families: BTreeSet<&str> = registry::FAMILIES.iter().map(|f| f.name).collect();
    for (name, family) in &native {
        assert!(families.contains(family), "{name}: no family {family}");
        let def = registry::native_def(name)
            .unwrap_or_else(|| panic!("{name}: a Native row without a registry native"));
        assert_eq!(def.spec.origin, NativeOrigin::Primitive, "{name}");
        assert_eq!(registry::family_of(name), Some(*family), "{name}");
        assert!(
            !NATIVES.iter().any(|s| s.name == *name),
            "{name}: a Native row still in grammar::NATIVES"
        );
    }
    for (family, def) in registry::natives() {
        if def.spec.origin == NativeOrigin::Primitive {
            assert_eq!(
                primitive_status(def.spec.name),
                Some(PrimitiveStatus::Native { family }),
                "{}: a registry primitive without its Native row",
                def.spec.name
            );
        }
    }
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

/// Phase 3d: a toolchain constant of type `ParserFn → ParserFn` that a registry family declares
/// without a port ([`registry::FnMapDef`] with no `func`, W10 S0a2) is accepted by both
/// algebras, and `withFn f p` with it keeps `p`'s information and records the gap named `f`
/// (the not-implemented outcome); the engine's table and the registry's are disjoint.
#[test]
fn with_fn_of_an_unported_constant_is_its_named_gap() {
    use crate::grammar::{InfoAlgebra, PARSER_FN_MAPS};
    let ported: BTreeSet<&str> = PARSER_FN_MAPS.iter().map(|f| f.id).collect();
    let mut checked = 0usize;
    for f in registry::fn_maps() {
        assert!(!ported.contains(f.id), "{} is in both tables", f.id);
        assert!(EngineAlgebra.has_native_fn(f.id), "{}", f.id);
        assert!(InfoAlgebra.has_native_fn(f.id), "{}", f.id);
        if f.func.is_some() {
            assert!(super::fnmap::parser_fn_map(f.id).is_some(), "{}", f.id);
            continue;
        }
        assert!(super::fnmap::parser_fn_map(f.id).is_none(), "{}", f.id);
        let value = Value::NativeFn(Arc::from(f.id));
        let inert = Value::Parser(Parser::from_fn(|_, s| s.mk_error("inert")));
        let g = native_fn(&nm("Lean.Parser.withFn"), &[value, inert])
            .unwrap_or_else(|e| panic!("{}: {e}", f.id));
        let s = run(&g);
        assert_eq!(s.gap, Some(EngineGap::NotImplemented(nm(f.id))), "{}", f.id);
        checked += 1;
    }
    assert_eq!(
        checked,
        registry::fn_maps().filter(|f| f.func.is_none()).count()
    );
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
        // A `ParserFn` (the merge of `html`, `contentWith`): the same inert parser, as the case
        // language passes a parser function ([`Value::Parser`]).
        ParamKind::ParserFn => Value::Parser(Parser::from_fn(|_, s| s.mk_error("inert"))),
        ParamKind::Str => Value::Str(Arc::from("x")),
        ParamKind::Nat => Value::Nat(0),
        ParamKind::Int => Value::Int(1),
        ParamKind::Bool => Value::Bool(false),
        ParamKind::Char => Value::Char('x'),
        ParamKind::Name => Value::Name(Name::dotted("k")),
        ParamKind::Strs => Value::Strs(Arc::from(vec![Arc::from("x")])),
        // One pair of each direction (`Mathlib.Tactic.Superscript.Mapping`).
        ParamKind::Mapping => Value::Mapping(Arc::new(crate::grammar::MappingRecord {
            name: Name::dotted("k.mapping"),
            module: Name::dotted("k"),
            to_special: vec![['1', '¹']],
            to_normal: vec![['¹', '1']],
        })),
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
            // The merge of `verso_quot`: `onFirstUse (p : Unit → Parser)`
            // (`Lean/DocString/Syntax.lean:61`) takes a function to a parser, as `recover'`;
            // a `Char → Bool` is no argument Lean could pass, and the port refuses it.
            "_private.Lean.DocString.Syntax.0.Lean.Doc.Parser.onFirstUse" => {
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
            PrimitiveStatus::Native { .. } => match registry::native_def(name) {
                Some(def) => {
                    if let Some(problem) = declared_behaviour_violation(def, s.gap.as_ref()) {
                        panic!("{problem}");
                    }
                }
                None => assert_eq!(s.gap, Some(EngineGap::NotImplemented(nm(name))), "{name}"),
            },
            PrimitiveStatus::Partial { .. } => assert!(s.gap.is_some(), "{name}"),
            PrimitiveStatus::NotImplemented { .. } => {
                assert_eq!(s.gap, Some(EngineGap::NotImplemented(nm(name))), "{name}")
            }
            PrimitiveStatus::Omitted => panic!("{name} has a native spec"),
        }
    }
}

/// What a registry native's run on sample arguments may record, by its declared function
/// (decision N2.5): `NotPorted` exactly its own named gap; `Ported` never a gap of its own
/// name; `Partial` no gap of its own name except `NotImplementedPart` gaps of a `pending` part.
/// `None` when the gap fits the declaration, else what is wrong.
fn declared_behaviour_violation(def: &NativeDef, gap: Option<&EngineGap>) -> Option<String> {
    let name = def.spec.name;
    let own = nm(name);
    match (def.func, gap) {
        (NativeFunc::NotPorted, Some(EngineGap::NotImplemented(n))) if *n == own => None,
        (NativeFunc::NotPorted, other) => Some(format!(
            "{name}: declared NotPorted, recorded {other:?} instead of its named gap"
        )),
        (NativeFunc::Ported(_), Some(g)) if g.name() == name => Some(format!(
            "{name}: declared Ported, recorded its own gap {g:?}"
        )),
        (NativeFunc::Ported(_), _) => None,
        (
            NativeFunc::Partial { pending, .. },
            Some(EngineGap::NotImplementedPart { native, part }),
        ) if *native == own => {
            let part = part.to_string();
            if pending.contains(&part.as_str()) {
                None
            } else {
                Some(format!(
                    "{name}: declared Partial with {pending:?}, recorded the part {part}"
                ))
            }
        }
        (NativeFunc::Partial { .. }, Some(g)) if g.name() == name => Some(format!(
            "{name}: declared Partial, recorded {g:?} (not a part gap)"
        )),
        (NativeFunc::Partial { .. }, _) => None,
    }
}

/// Gate G-REG (decision N2.5): every native of the registry, applied to sample arguments of its
/// specification and run, behaves as its family declares it ([`declared_behaviour_violation`]).
/// (That each `pending` part of a `Partial` native is reached by a case of the family's replay
/// is the oracle harness's check, N5.2 point 7.)
#[test]
fn registry_natives_behave_as_declared() {
    let mut checked = 0usize;
    for (_, def) in registry::natives() {
        let args: Vec<Value<Parser>> = def
            .spec
            .params
            .iter()
            .map(|p| sample(p.kind, def.spec.name))
            .collect();
        let name = nm(def.spec.name);
        let f = native_fn(&name, &args).unwrap_or_else(|e| panic!("{}: {e}", def.spec.name));
        let s = run(&f);
        if let Some(problem) = declared_behaviour_violation(def, s.gap.as_ref()) {
            panic!("{problem}");
        }
        // The information side reaches the same declaration.
        if let Err(e) = crate::grammar::native_info(&name, &args) {
            panic!("{}: {e}", def.spec.name);
        }
        checked += 1;
    }
    // Every registry native: 81 (comment 5, interp 1, crossref 7, script 1, html 6, verso 1,
    // verso_quot 34, toml 26), written before the first run of S0a2.
    assert_eq!(registry::natives().count(), 81, "the registry's natives");
    assert_eq!(checked, 81, "the natives checked");
}

/// The planted faults of [`registry_natives_behave_as_declared`] (gate G-REG): a native declared
/// `Ported` whose function records its own gap, one declared `NotPorted` that records nothing,
/// and one declared `Partial` that records a part it does not list are each reported.
#[test]
fn a_native_that_breaks_its_declaration_is_reported() {
    fn builder(
        _: &registry::FnArgs<'_>,
    ) -> Result<crate::parser::ParserFn, crate::grammar::CompileError> {
        Ok(super::gaps::not_implemented_fn(nm(
            "Lean.Parser.Command.commentBody",
        )))
    }
    let def = |func| NativeDef {
        spec: registry::primitive("Lean.Parser.Command.commentBody", &[]),
        lean: "planted",
        info: |_| Ok(crate::grammar::combinators::default_info()),
        func,
        antiquots: &[],
    };
    let own = EngineGap::NotImplemented(nm("Lean.Parser.Command.commentBody"));
    assert!(declared_behaviour_violation(&def(NativeFunc::Ported(builder)), Some(&own)).is_some());
    assert!(declared_behaviour_violation(&def(NativeFunc::Ported(builder)), None).is_none());
    assert!(declared_behaviour_violation(&def(NativeFunc::NotPorted), None).is_some());
    assert!(declared_behaviour_violation(&def(NativeFunc::NotPorted), Some(&own)).is_none());
    let partial = def(NativeFunc::Partial {
        builder,
        pending: &["Lean.Doc.Parser.codeFn"],
    });
    let part = |p: &str| EngineGap::NotImplementedPart {
        native: nm("Lean.Parser.Command.commentBody"),
        part: nm(p),
    };
    assert!(
        declared_behaviour_violation(&partial, Some(&part("Lean.Doc.Parser.codeFn"))).is_none()
    );
    assert!(
        declared_behaviour_violation(&partial, Some(&part("Lean.Doc.Parser.textFn"))).is_some()
    );
    assert!(declared_behaviour_violation(&partial, Some(&own)).is_some());
}

/// The `opaque` names of the embedded toolchain grammar (`data/core.jsonl`): every `def` record
/// of form `opaque` and every `opaque` node of a tree.
fn embedded_opaque_names() -> BTreeSet<String> {
    fn walk(v: &serde_json::Value, out: &mut BTreeSet<String>) {
        let mut todo = vec![v];
        while let Some(v) = todo.pop() {
            match v {
                serde_json::Value::Object(m) => {
                    if m.get("t").and_then(|t| t.as_str()) == Some("opaque") {
                        if let Some(n) = m.get("name").and_then(|n| n.as_str()) {
                            out.insert(n.to_owned());
                        }
                    }
                    todo.extend(m.values());
                }
                serde_json::Value::Array(a) => todo.extend(a),
                _ => {}
            }
        }
    }
    let mut out = BTreeSet::new();
    for line in crate::grammar::embedded::CORE_JSONL.lines() {
        let record: serde_json::Value =
            serde_json::from_str(line).unwrap_or_else(|e| panic!("core.jsonl: {e}"));
        if record.get("form").and_then(|f| f.as_str()) == Some("opaque") {
            if let Some(n) = record.get("name").and_then(|n| n.as_str()) {
                out.insert(n.to_owned());
            }
        }
        walk(&record, &mut out);
    }
    out
}

/// Real Lean's list of the toolchain constants of type `ParserFn → ParserFn`
/// (`tests/fixtures/engine/fn_types.out`, written by `tests/fixtures/engine/fn_types.lean`; its
/// regeneration is `tests/engine_fn_types.rs`).
const FN_TYPES: &str = include_str!("../../tests/fixtures/engine/fn_types.out");

/// The function-map half of [`registry_is_closed`]: what differs between real Lean's list of
/// the constants of type `ParserFn → ParserFn` and the engine's ports (`engine`) together with
/// the registry's function maps (`registry`), and the ids in both tables. Empty when closed.
fn fn_map_problems(engine: &BTreeSet<&str>, registry: &BTreeSet<&str>) -> Vec<String> {
    let lean: BTreeSet<&str> = FN_TYPES
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .filter(|(ty, _)| *ty == "ParserFn")
        .map(|(_, name)| name)
        .collect();
    let mut problems = Vec::new();
    for id in engine.intersection(registry) {
        problems.push(format!("{id}: an engine port and a registry function map"));
    }
    let ours: BTreeSet<&str> = engine.union(registry).copied().collect();
    for id in lean.difference(&ours) {
        problems.push(format!("{id}: a toolchain constant declared nowhere"));
    }
    for id in ours.difference(&lean) {
        problems.push(format!(
            "{id}: not a toolchain constant of type ParserFn → ParserFn"
        ));
    }
    problems
}

/// Gate G-REG (decision N2.5): the registry is closed. No name is declared twice across the
/// families, nor in both the registry and the grammar's [`NATIVES`] (the grammar would shadow
/// the registry), and [`NATIVES`] holds primitives only (since step S0a2); every `opaque` name of
/// the embedded toolchain grammar is a registry native of origin `Opaque`; every registry native
/// of origin `Opaque` outside the Mathlib layer (`Mathlib.`, `ProofWidgets.`) occurs in the
/// embedded grammar. The 69 is the count of the 69 toolchain rows of the dump's `opaque.tsv`,
/// written before the first run. The engine's 12 ports of `ParserFn → ParserFn` constants plus
/// the registry's function maps are exactly real Lean's list ([`fn_map_problems`]; 12 + 22 = 34,
/// written before the first run of S0a2 from the fixture).
#[test]
fn registry_is_closed() {
    assert_eq!(
        registry::duplicate_names(registry::FAMILIES),
        Vec::<&str>::new()
    );
    let grammar: BTreeSet<&str> = NATIVES.iter().map(|s| s.name).collect();
    for (family, def) in registry::natives() {
        assert!(
            !grammar.contains(def.spec.name),
            "{} ({family}) is also in grammar::NATIVES",
            def.spec.name
        );
    }
    for spec in NATIVES {
        assert_eq!(
            spec.origin,
            NativeOrigin::Primitive,
            "{}: a hand-written parser outside the registry",
            spec.name
        );
    }
    let embedded = embedded_opaque_names();
    assert_eq!(embedded.len(), 69, "the toolchain's opaque names");
    for name in &embedded {
        assert!(
            registry::native_def(name).is_some_and(|d| d.spec.origin == NativeOrigin::Opaque),
            "the toolchain's opaque {name} is not a registry native"
        );
    }
    for (family, def) in registry::natives() {
        let name = def.spec.name;
        if def.spec.origin == NativeOrigin::Opaque
            && !name.starts_with("Mathlib.")
            && !name.starts_with("ProofWidgets.")
        {
            assert!(
                embedded.contains(name),
                "{name} ({family}) is not an opaque name of the toolchain"
            );
        }
    }
    let engine: BTreeSet<&str> = super::fnmap::FN_MAP_IDS.iter().copied().collect();
    let maps: BTreeSet<&str> = registry::fn_maps().map(|f| f.id).collect();
    assert_eq!((engine.len(), maps.len()), (12, 22), "the function maps");
    assert_eq!(fn_map_problems(&engine, &maps), Vec::<String>::new());
}

/// The planted faults of the function-map half of [`registry_is_closed`] (gate G-REG): a
/// registry function map dropped, one declared that Lean does not have, and one declared by the
/// engine and a family both are each reported, as exactly that id.
#[test]
fn a_function_map_out_of_step_with_lean_is_reported() {
    let engine: BTreeSet<&str> = super::fnmap::FN_MAP_IDS.iter().copied().collect();
    let maps: BTreeSet<&str> = registry::fn_maps().map(|f| f.id).collect();
    let mut dropped = maps.clone();
    assert!(dropped.remove("Lean.Parser.interpolatedStrFn"));
    assert_eq!(
        fn_map_problems(&engine, &dropped),
        ["Lean.Parser.interpolatedStrFn: a toolchain constant declared nowhere"]
    );
    let mut foreign = maps.clone();
    foreign.insert("Lean.Parser.plantedFn");
    assert_eq!(
        fn_map_problems(&engine, &foreign),
        ["Lean.Parser.plantedFn: not a toolchain constant of type ParserFn → ParserFn"]
    );
    let mut twice = maps;
    twice.insert("Lean.Parser.atomicFn");
    assert_eq!(
        fn_map_problems(&engine, &twice),
        ["Lean.Parser.atomicFn: an engine port and a registry function map"]
    );
}

/// The planted fault of [`registry_is_closed`] (gate G-REG): a native declared twice (the family
/// `comment` listed a second time) is reported, every one of its five names.
#[test]
fn a_native_declared_twice_is_reported() {
    let mut families: Vec<&registry::Family> = registry::FAMILIES.to_vec();
    families.push(&crate::native::comment::FAMILY);
    assert_eq!(
        registry::duplicate_names(&families),
        vec![
            "Lean.Parser.Command.commentBody",
            "Lean.Parser.Command.docCommentOpen",
            "Lean.Doc.Parser.ifVerso",
            "Lean.Doc.Parser.ifVersoModuleDocs",
            "Lean.Doc.Parser.withoutVersoSyntax",
        ]
    );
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

/// W10 (decision N2.5): the gap of a part of a native ported in part counts under the native's
/// name, reports its part apart (the pass's column `gap_part`), and its error says both; every
/// other gap has no part.
#[test]
fn a_part_gap_is_named_by_its_native_with_the_part_apart() {
    let gap = EngineGap::NotImplementedPart {
        native: nm("Lean.Parser.Command.versoCommentBody"),
        part: nm("Lean.Doc.Parser.codeFn"),
    };
    assert_eq!(gap.name(), "Lean.Parser.Command.versoCommentBody");
    assert_eq!(gap.part(), Some("Lean.Doc.Parser.codeFn".to_owned()));
    assert_eq!(EngineGap::NotImplemented(nm("x")).part(), None);
    assert_eq!(EngineGap::DepthLimit(160).part(), None);
    let marked = gap.clone();
    let f: crate::parser::ParserFn = Arc::new(move |_, s: &mut ParserState| {
        s.mark_gap(marked.clone());
    });
    let s = run(&f);
    assert_eq!(s.gap, Some(gap));
    assert_eq!(
        s.error_msg.as_ref().map(|e| e.unexpected.as_str()),
        Some("not implemented: Lean.Parser.Command.versoCommentBody (Lean.Doc.Parser.codeFn)")
    );
}

/// The names of the records of the embedded toolchain grammar (`data/core.jsonl`): the
/// constants the grammar compiler answers for from data.
fn embedded_record_names() -> BTreeSet<String> {
    crate::grammar::embedded::CORE_JSONL
        .lines()
        .filter_map(|line| {
            let record: serde_json::Value =
                serde_json::from_str(line).unwrap_or_else(|e| panic!("core.jsonl: {e}"));
            record
                .get("name")
                .and_then(|n| n.as_str())
                .map(str::to_owned)
        })
        .collect()
}

/// What answers for `name` besides the registry's natives and function maps (the `answered`
/// argument of [`registry::helper_problems`]): a primitive of [`NATIVES`], a function map or a
/// function value of the engine, a record of the embedded grammar data.
fn answered_elsewhere(records: &BTreeSet<String>, name: &str) -> Option<&'static str> {
    if NATIVES.iter().any(|s| s.name == name) {
        Some("a native of grammar::NATIVES")
    } else if super::fnmap::FN_MAP_IDS.contains(&name) {
        Some("a function map of the engine")
    } else if crate::grammar::native_function(name).is_some() {
        Some("a native function value of the grammar")
    } else if records.contains(name) {
        Some("a record of the grammar data")
    } else {
        None
    }
}

/// The lines of `text` that reach into the registry's helper table: a call of `helper_def`,
/// `helper_among` or `registry::helpers`, or a read of a family's `helpers` field.
fn helper_table_uses(text: &str) -> Vec<&str> {
    text.lines()
        .filter(|line| {
            let code = line.trim_start();
            !code.starts_with("//")
                && ["helper_def(", "helper_among(", "::helpers()", ".helpers"]
                    .iter()
                    .any(|needle| code.contains(needle))
        })
        .collect()
}

/// The files below `dir` (paths relative to `root`, `/`-separated) whose code reaches into the
/// helper table.
fn helper_table_users(root: &std::path::Path, dir: &std::path::Path, out: &mut Vec<String>) {
    let entries = std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
    for entry in entries {
        let path = entry
            .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
            .path();
        if path.is_dir() {
            helper_table_users(root, &path, out);
        } else if path.extension().is_some_and(|x| x == "rs") {
            let text = std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            if !helper_table_uses(&text).is_empty() {
                let relative = path.strip_prefix(root).unwrap_or(&path);
                out.push(
                    relative
                        .components()
                        .map(|c| c.as_os_str().to_string_lossy().into_owned())
                        .collect::<Vec<_>>()
                        .join("/"),
                );
            }
        }
    }
}

/// Gate G-REG, the helpers (W10 step S0c2): the registry's helper table is closed
/// ([`registry::helper_problems`]: every helper name declared once; none a native, a function
/// map, a native of [`NATIVES`], a function of the engine or a record of the embedded grammar
/// data), and **nothing of the crate reaches a helper through the table**: for every declared
/// helper the grammar's specification lookup, the engine's native dispatch and the compiler
/// over the embedded grammar do not know its name, and no source file of the crate besides the
/// registry itself (and these tests) calls the table's lookups or reads a family's `helpers`.
/// So a helper can change nothing the engine parses; it exists for the replay of the oracle
/// cases (`tests/native/harness/expr.rs`). The number of helpers is not pinned here (a track
/// adds its own without editing this file; the family's replay test counts its cases without
/// a port).
#[test]
fn registry_helpers_are_closed() {
    use crate::grammar::{embedded, CompileError, Compiler, GrammarCompiler};
    let records = embedded_record_names();
    // The embedded data has 666 named records (counted from `data/core.jsonl` before the first
    // run).
    assert_eq!(records.len(), 666, "the records of the embedded grammar");
    assert_eq!(
        registry::helper_problems(registry::FAMILIES, &|name| answered_elsewhere(
            &records, name
        )),
        Vec::<String>::new()
    );
    let grammar = match embedded::core_grammar() {
        Ok(g) => Arc::new(g),
        Err(e) => panic!("the shipped grammar loads: {e:?}"),
    };
    let compiler = Compiler::new(EngineAlgebra, grammar);
    let mut checked = 0usize;
    for (family, helper) in registry::helpers() {
        let name = nm(helper.name);
        assert!(
            native_spec(&name).is_none(),
            "{} ({family}): the grammar has a specification for a helper",
            helper.name
        );
        assert!(
            matches!(native_fn(&name, &[]), Err(CompileError::UnknownNative(_))),
            "{} ({family}): the engine dispatches a helper",
            helper.name
        );
        assert!(
            matches!(
                compiler.eval_const(&name),
                Err(CompileError::UnknownConstant(_))
            ),
            "{} ({family}): the compiler answers for a helper",
            helper.name
        );
        assert_eq!(
            registry::helper_def(helper.name).map(|d| d.name),
            Some(helper.name)
        );
        checked += 1;
    }
    eprintln!("registry helpers checked: {checked}");
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut users = Vec::new();
    helper_table_users(&src, &src, &mut users);
    users.sort();
    assert_eq!(
        users,
        ["engine/tests.rs", "native/registry.rs"],
        "source files that reach into the helper table"
    );
}

/// The planted faults of [`registry_helpers_are_closed`] (gate G-REG): a helper declared
/// twice, one named like a native, like a registry function map, like a native of
/// [`NATIVES`], like a function map of the engine, like a record of the grammar data, and one
/// without its Lean source are each reported, as exactly that problem; a helper with a name of
/// its own is not; and a line of code that reaches into the table is seen by the source scan.
#[test]
fn a_helper_out_of_step_is_reported() {
    use registry::{Family, HelperDef};
    fn build(_: &registry::FnArgs<'_>) -> Result<Value<Parser>, crate::grammar::CompileError> {
        Ok(Value::Bool(true))
    }
    const fn helper(name: &'static str, lean: &'static str) -> HelperDef {
        HelperDef { name, lean, build }
    }
    static OWN: Family = Family {
        name: "test",
        natives: &[],
        fn_maps: &[],
        helpers: &[helper("Test.Family.ownFn", "Test.lean:1")],
    };
    static TWICE: Family = Family {
        name: "test",
        natives: &[],
        fn_maps: &[],
        helpers: &[
            helper("Test.Family.ownFn", "Test.lean:1"),
            helper("Test.Family.ownFn", "Test.lean:2"),
        ],
    };
    static CLASHES: Family = Family {
        name: "test",
        natives: &[],
        fn_maps: &[],
        helpers: &[
            helper("Lean.Parser.Command.commentBody", "Test.lean:1"),
            helper("Lean.Parser.interpolatedStrFn", "Test.lean:2"),
            helper("Lean.Parser.andthen", "Test.lean:3"),
            helper("Lean.Parser.atomicFn", "Test.lean:4"),
            helper("Lean.Parser.Command.docComment", "Test.lean:5"),
            helper("Test.Family.noSource", ""),
        ],
    };
    let records = embedded_record_names();
    let problems = |test: &'static Family| -> Vec<String> {
        let mut families: Vec<&Family> = registry::FAMILIES.to_vec();
        families.push(test);
        registry::helper_problems(&families, &|name| answered_elsewhere(&records, name))
    };
    assert_eq!(problems(&OWN), Vec::<String>::new());
    assert_eq!(
        problems(&TWICE),
        ["Test.Family.ownFn: a helper declared twice"]
    );
    assert_eq!(
        problems(&CLASHES),
        [
            "Lean.Parser.Command.commentBody: a helper (test) and a native (comment)",
            "Lean.Parser.interpolatedStrFn: a helper (test) and a function map (interp)",
            "Lean.Parser.andthen: a helper (test) and a native of grammar::NATIVES",
            "Lean.Parser.atomicFn: a helper (test) and a function map of the engine",
            "Lean.Parser.Command.docComment: a helper (test) and a record of the grammar data",
            "Test.Family.noSource: a helper without its Lean source",
        ]
    );
    // The lookup over a given list finds the test family's helper; the registry's does not.
    assert!(registry::helper_among(&[&OWN], "Test.Family.ownFn").is_some());
    assert!(registry::helper_def("Test.Family.ownFn").is_none());
    // The source scan.
    assert_eq!(
        helper_table_uses("let d = registry::helper_def(name);\n// helper_def( in a comment\n"),
        ["let d = registry::helper_def(name);"]
    );
    assert_eq!(
        helper_table_uses("    for h in family.helpers {\n    helpers: &[],\n").len(),
        1
    );
}
