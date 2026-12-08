//! Unit tests of [`super::run_nested`] and [`super::run_fresh_state`] (step S0b; gate
//! G-CACHE-UNIT and the helper unit tests of the native design, N3.2): small parsers written
//! here, an empty environment.

use super::{run_fresh_state, run_nested};
use crate::engine::faults::{with_fault, EngineFault};
use crate::engine::gaps::depth_guard_fn;
use crate::name::Name;
use crate::native::faults::{NESTED, SHARES_CACHE};
use crate::parser::{
    with_cache_fn, CacheableParserContext, EmptyEnv, EngineGap, InputContext, ParserCacheEntry,
    ParserCacheKey, ParserContext, ParserFn, ParserModuleContext, ParserState,
};
use crate::syntax::{BytePos, SourceInfo, Syntax};
use crate::token::TokenTable;
use std::sync::Arc;

fn context(input: &str) -> ParserContext {
    ParserContext::for_run(
        InputContext::new(input, "<outer>"),
        ParserModuleContext::new(Arc::new(EmptyEnv)),
        TokenTable::new(),
    )
}

/// Reads ASCII letters from the position and pushes them as one atom (an atom `""` when there
/// is none).
fn letters() -> ParserFn {
    Arc::new(|c: &ParserContext, s: &mut ParserState| {
        let start = s.pos;
        let mut pos = start;
        while !c.input.at_end(pos) && c.input.get(pos).is_ascii_alphabetic() {
            pos = c.input.next(pos);
        }
        let text = c.input.extract(start, pos).to_owned();
        s.push_syntax(Syntax::atom(SourceInfo::None, &text));
        s.set_pos(pos);
    })
}

/// [`letters`] through the parser cache under the name `letters`.
fn cached_letters() -> ParserFn {
    with_cache_fn(Name::mk_simple("letters"), letters())
}

fn gap_fn(name: &str) -> ParserFn {
    let name = Name::dotted(name);
    Arc::new(move |_c: &ParserContext, s: &mut ParserState| {
        s.mark_gap(EngineGap::NotImplemented(name.clone()));
    })
}

fn top_atom(s: &ParserState) -> String {
    s.stx_stack
        .back()
        .map(|stx| stx.get_atom_val().to_owned())
        .unwrap_or_default()
}

/// The key under which [`cached_letters`] caches at `pos` in a context with the default cacheable
/// part.
fn letters_key(pos: BytePos) -> ParserCacheKey {
    ParserCacheKey {
        context: CacheableParserContext::default(),
        parser_name: Name::mk_simple("letters"),
        pos,
    }
}

/// The case `nested-cache-collision` for [`run_nested`]: the outer run caches `letters` at
/// position 0 of `"aaa"`; the nested run on `"bb"` asks the same key. With a fresh inner cache
/// (Lean's `mkParserState`) the inner run reads `"bb"` and the outer cache keeps its one entry,
/// unchanged. `Err` names what broke.
fn nested_cache_collision() -> Result<(), String> {
    let c = context("aaa");
    let mut s = ParserState::new("aaa", BytePos::ZERO);
    cached_letters()(&c, &mut s);
    let before = s.cache.parser_cache.len();
    let inner = run_nested(
        &cached_letters(),
        InputContext::new("bb", "<superscript>"),
        &c,
        &mut s,
    );
    let mut broken = Vec::new();
    if top_atom(&inner) != "bb" {
        broken.push(format!("inner result {:?}, not \"bb\"", top_atom(&inner)));
    }
    if inner.pos != BytePos::new(2) {
        broken.push(format!("inner position {:?}", inner.pos));
    }
    if s.cache.parser_cache.len() != before {
        broken.push(format!(
            "outer cache has {} entries, had {before}",
            s.cache.parser_cache.len()
        ));
    }
    match s.cache.parser_cache.get(&letters_key(BytePos::ZERO)) {
        Some(entry) if entry.stx.get_atom_val() == "aaa" => {}
        other => broken.push(format!("outer entry changed: {other:?}")),
    }
    if broken.is_empty() {
        Ok(())
    } else {
        Err(broken.join("; "))
    }
}

/// The case `nested-cache-collision` for [`run_fresh_state`]: an outer cache entry for the key
/// the rerun asks (`letters` at 0) holds a result the input does not give (`"zzz"`); the rerun
/// from a fresh state must not see it and must leave the outer cache as it was.
fn fresh_state_cache_collision() -> Result<(), String> {
    let c = context("aaa");
    let mut s = ParserState::new("aaa", BytePos::new(3));
    s.cache.parser_cache.insert(
        letters_key(BytePos::ZERO),
        ParserCacheEntry {
            stx: Syntax::atom(SourceInfo::None, "zzz"),
            lhs_prec: 0,
            new_pos: BytePos::new(3),
            error_msg: None,
        },
    );
    let inner = run_fresh_state(&cached_letters(), &c, BytePos::ZERO, &mut s);
    let mut broken = Vec::new();
    if top_atom(&inner) != "aaa" {
        broken.push(format!("inner result {:?}, not \"aaa\"", top_atom(&inner)));
    }
    if s.cache.parser_cache.len() != 1 {
        broken.push(format!(
            "outer cache has {} entries, had 1",
            s.cache.parser_cache.len()
        ));
    }
    if broken.is_empty() {
        Ok(())
    } else {
        Err(broken.join("; "))
    }
}

#[test]
fn nested_cache_collision_keeps_the_caches_apart() {
    assert_eq!(nested_cache_collision(), Ok(()));
    assert_eq!(fresh_state_cache_collision(), Ok(()));
}

/// Planted fault `nested`/`shares-cache` (G-CACHE-UNIT): both cases must break.
#[test]
fn planted_shares_cache_breaks_nested_cache_collision() {
    let fault = EngineFault::Native {
        family: NESTED,
        fault: SHARES_CACHE,
    };
    let nested = with_fault(fault, nested_cache_collision);
    let fresh = with_fault(fault, fresh_state_cache_collision);
    assert!(nested.is_err(), "run_nested: the fault was not caught");
    assert!(fresh.is_err(), "run_fresh_state: the fault was not caught");
    // Outside the fault both pass again (the switch is per call).
    assert_eq!(nested_cache_collision(), Ok(()));
}

#[test]
fn a_gap_marked_inside_survives_both_helpers() {
    let c = context("aaa");
    let mut s = ParserState::new("aaa", BytePos::ZERO);
    let inner = run_nested(
        &gap_fn("Inner.gap"),
        InputContext::new("bb", "<superscript>"),
        &c,
        &mut s,
    );
    assert!(inner.has_error(), "the gap fails the inner run");
    assert_eq!(inner.gap, None, "the gap moved out");
    assert_eq!(
        s.gap,
        Some(EngineGap::NotImplemented(Name::dotted("Inner.gap")))
    );
    let mut s = ParserState::new("aaa", BytePos::ZERO);
    let inner = run_fresh_state(&gap_fn("Rerun.gap"), &c, BytePos::new(1), &mut s);
    assert!(inner.has_error());
    assert_eq!(
        s.gap,
        Some(EngineGap::NotImplemented(Name::dotted("Rerun.gap")))
    );
}

#[test]
fn a_gap_marked_before_the_call_is_kept() {
    let c = context("aaa");
    let first = EngineGap::NotImplemented(Name::dotted("Outer.first"));
    for fresh in [false, true] {
        // The inner run marks another gap: the first of the whole run stays.
        let mut s = ParserState::new("aaa", BytePos::ZERO);
        s.gap = Some(first.clone());
        let p = gap_fn("Inner.second");
        let inner = if fresh {
            run_fresh_state(&p, &c, BytePos::ZERO, &mut s)
        } else {
            run_nested(&p, InputContext::new("b", "<s>"), &c, &mut s)
        };
        assert!(inner.has_error());
        assert_eq!(s.gap, Some(first.clone()), "fresh = {fresh}");
        // The inner run marks none: the gap is still there afterwards.
        let mut s = ParserState::new("aaa", BytePos::ZERO);
        s.gap = Some(first.clone());
        let inner = if fresh {
            run_fresh_state(&letters(), &c, BytePos::ZERO, &mut s)
        } else {
            run_nested(&letters(), InputContext::new("b", "<s>"), &c, &mut s)
        };
        assert_eq!(inner.gap, None);
        assert_eq!(s.gap, Some(first.clone()), "fresh = {fresh}");
    }
}

#[test]
fn the_depth_goes_on_from_the_outer_value_and_comes_back() {
    let c = context("aaa");
    // Three guarded levels on top of an outer depth of 5 with a limit of 7: the third level
    // meets the limit inside the inner run.
    let p = depth_guard_fn(depth_guard_fn(depth_guard_fn(letters())));
    for fresh in [false, true] {
        let mut s = ParserState::new("aaa", BytePos::ZERO);
        s.depth = 5;
        s.deepest = 5;
        s.max_depth = 7;
        let _inner = if fresh {
            run_fresh_state(&p, &c, BytePos::ZERO, &mut s)
        } else {
            run_nested(&p, InputContext::new("b", "<s>"), &c, &mut s)
        };
        assert_eq!(s.depth, 5, "fresh = {fresh}");
        assert_eq!(s.deepest, 7, "fresh = {fresh}");
        assert_eq!(s.gap, Some(EngineGap::DepthLimit(7)), "fresh = {fresh}");
        // Under the limit: no gap, the deepest level counted.
        let mut s = ParserState::new("aaa", BytePos::ZERO);
        s.depth = 2;
        s.deepest = 2;
        let marks_before = Some(Vec::new());
        s.depth_marks = marks_before;
        let inner = if fresh {
            run_fresh_state(&p, &c, BytePos::ZERO, &mut s)
        } else {
            run_nested(&p, InputContext::new("b", "<s>"), &c, &mut s)
        };
        assert!(!inner.has_error());
        assert_eq!((s.depth, s.deepest, s.gap.clone()), (2, 5, None));
        let marks: Vec<usize> = s
            .depth_marks
            .as_ref()
            .map(|m| m.iter().map(|(d, _)| *d).collect())
            .unwrap_or_default();
        assert_eq!(
            marks,
            vec![3, 4, 5],
            "the depth marks come back, fresh = {fresh}"
        );
    }
}

#[test]
fn lean_stderr_is_appended_in_order() {
    let c = context("aaa");
    let p: ParserFn = Arc::new(|_c: &ParserContext, s: &mut ParserState| {
        s.lean_eprint("inner".to_owned());
    });
    for fresh in [false, true] {
        let mut s = ParserState::new("aaa", BytePos::ZERO);
        s.lean_eprint("outer".to_owned());
        let inner = if fresh {
            run_fresh_state(&p, &c, BytePos::ZERO, &mut s)
        } else {
            run_nested(&p, InputContext::new("b", "<s>"), &c, &mut s)
        };
        assert!(inner.lean_stderr.is_empty());
        assert_eq!(s.lean_stderr, vec!["outer".to_owned(), "inner".to_owned()]);
    }
}

/// What the inner parser sees: the context's cacheable part, its input, the state it starts
/// from. `run_nested` gives Lean's `ParserFn.run` context (the default cacheable part, the new
/// input); `run_fresh_state` the caller's context and a new state at the position.
#[test]
fn the_inner_run_starts_as_lean_says() {
    let outer_c = context("hello world").map_cacheable(&|_c: &CacheableParserContext| {
        CacheableParserContext {
            prec: 50,
            quot_depth: 1,
            suppress_inside_quot: true,
            saved_pos: Some(BytePos::new(2)),
            forbidden_tks: Arc::from(vec![crate::token::Token::from("do")]),
        }
    });
    type Seen = (CacheableParserContext, String, usize, BytePos, usize, usize);
    let seen = Arc::new(std::sync::Mutex::new(None::<Seen>));
    let record = seen.clone();
    let p: ParserFn = Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        if let Ok(mut slot) = record.lock() {
            *slot = Some((
                c.cacheable.clone(),
                c.input.input_string().to_owned(),
                s.stack_size(),
                s.pos,
                s.recovered_errors.len(),
                s.cache.parser_cache.len(),
            ));
        }
    });
    let mut s = ParserState::new("hello world", BytePos::new(6));
    s.push_syntax(Syntax::mk_atom("outer"));
    s.lhs_prec = 70;
    s.recovered_errors.push(crate::parser::RecoveredError {
        pos: BytePos::ZERO,
        stack: crate::syntax::SyntaxStack::empty(),
        error: crate::parser::ParserError::expected("x"),
    });
    cached_letters()(&outer_c, &mut s);
    let inner = run_nested(&p, InputContext::new("ab", "<s>"), &outer_c, &mut s);
    let got = seen.lock().map(|g| g.clone()).unwrap_or(None);
    let Some((cacheable, input, stack, pos, recovered, cached)) = got else {
        panic!("the inner parser did not run");
    };
    assert_eq!(cacheable, CacheableParserContext::default());
    assert_eq!(input, "ab");
    assert_eq!((stack, pos, recovered, cached), (0, BytePos::ZERO, 0, 0));
    assert_eq!(inner.lhs_prec, 0);
    // The outer state keeps its stack and its recovered errors.
    assert_eq!(s.stack_size(), 2);
    assert_eq!(s.recovered_errors.len(), 1);

    let inner = run_fresh_state(&p, &outer_c, BytePos::new(6), &mut s);
    let got = seen.lock().map(|g| g.clone()).unwrap_or(None);
    let Some((cacheable, input, stack, pos, recovered, cached)) = got else {
        panic!("the inner parser did not run");
    };
    assert_eq!(cacheable, outer_c.cacheable);
    assert_eq!(input, "hello world");
    assert_eq!((stack, pos, recovered, cached), (0, BytePos::new(6), 0, 0));
    assert_eq!(inner.lhs_prec, 0);
    assert_eq!(s.stack_size(), 2);
}
