//! Unit tests of the `parser` module: the data operations and the context and cache adaptors.

use super::*;
use crate::syntax::{BytePos, Span, Syntax};
use crate::token::Token;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};

fn toks(list: &[&str]) -> Vec<Token> {
    list.iter().map(|t| Token::from(*t)).collect()
}

fn n(text: &str) -> Name {
    Name::dotted(text)
}

/// A small environment: fixed namespaces and categories, no parser constants.
#[derive(Default)]
struct TestEnv {
    namespaces: Vec<Name>,
    categories: BTreeMap<Name, ParserCategory>,
    tokens: TokenTable,
    scoped: BTreeMap<Name, Vec<&'static str>>,
}

impl ParserEnv for TestEnv {
    fn category(&self, name: &Name) -> Option<&ParserCategory> {
        self.categories.get(name)
    }
    fn category_names(&self) -> Vec<Name> {
        self.categories.keys().cloned().collect()
    }
    fn token_table(&self) -> TokenTable {
        self.tokens.clone()
    }
    fn is_syntax_node_kind(&self, _kind: &Name) -> bool {
        false
    }
    fn alias(&self, _alias: &Name) -> Option<&AliasEntry<Parser>> {
        None
    }
    fn contains_parser_const(&self, _decl_name: &Name) -> bool {
        false
    }
    fn eval_parser_const(&self, decl_name: &Name) -> Result<ParserConst, ParserConstError> {
        Err(ParserConstError::Unknown(decl_name.clone()))
    }
    fn resolve_parser_name(
        &self,
        _ns: &Name,
        _open: &[OpenDecl],
        ident: &Syntax,
    ) -> Vec<ParserResolution> {
        let name = ident.get_id().erase_macro_scopes();
        if self.categories.contains_key(&name) {
            vec![ParserResolution::Category(name)]
        } else {
            Vec::new()
        }
    }
    fn is_namespace(&self, ns: &Name) -> bool {
        self.namespaces.contains(ns)
    }
    fn activate_scoped(&self, ns: &Name) -> Option<EnvRef> {
        let added = self.scoped.get(ns)?;
        let mut tokens = self.tokens.clone();
        for token in added {
            tokens.insert(token);
        }
        let mut scoped = self.scoped.clone();
        scoped.remove(ns);
        Some(Arc::new(TestEnv {
            namespaces: self.namespaces.clone(),
            categories: self.categories.clone(),
            tokens,
            scoped,
        }))
    }
}

fn context(input: &str, env: TestEnv) -> ParserContext {
    let tokens = env.token_table();
    ParserContext::for_run(
        InputContext::new(input, "test.lean"),
        ParserModuleContext::new(Arc::new(env)),
        tokens,
    )
}

#[test]
fn first_tokens_lattice() {
    use FirstTokens::{Epsilon, OptTokens, Tokens, Unknown};
    let a = || toks(&["a"]);
    let b = || toks(&["b"]);
    let ab = || toks(&["a", "b"]);
    // seq
    assert_eq!(Epsilon.seq(&Tokens(a())), Tokens(a()));
    assert_eq!(Epsilon.seq(&Unknown), Unknown);
    assert_eq!(OptTokens(a()).seq(&OptTokens(b())), OptTokens(ab()));
    assert_eq!(OptTokens(a()).seq(&Tokens(b())), Tokens(ab()));
    assert_eq!(OptTokens(a()).seq(&Unknown), Unknown);
    assert_eq!(OptTokens(a()).seq(&Epsilon), OptTokens(a()));
    assert_eq!(Tokens(a()).seq(&Tokens(b())), Tokens(a()));
    assert_eq!(Unknown.seq(&Tokens(b())), Unknown);
    // merge
    assert_eq!(Epsilon.merge(&Tokens(a())), OptTokens(a()));
    assert_eq!(Tokens(a()).merge(&Epsilon), OptTokens(a()));
    assert_eq!(Epsilon.merge(&Epsilon), Epsilon);
    assert_eq!(Epsilon.merge(&Unknown), Unknown);
    assert_eq!(Tokens(a()).merge(&Tokens(b())), Tokens(ab()));
    assert_eq!(OptTokens(a()).merge(&OptTokens(b())), OptTokens(ab()));
    assert_eq!(Tokens(a()).merge(&OptTokens(b())), OptTokens(ab()));
    assert_eq!(OptTokens(a()).merge(&Tokens(b())), OptTokens(ab()));
    assert_eq!(Tokens(a()).merge(&Unknown), Unknown);
    assert_eq!(Unknown.merge(&OptTokens(a())), Unknown);
    // printing
    assert_eq!(Epsilon.to_string(), "epsilon");
    assert_eq!(Unknown.to_string(), "unknown");
    assert_eq!(Tokens(ab()).to_string(), "[a, b]");
    assert_eq!(OptTokens(a()).to_string(), "?[a]");
    assert_eq!(Tokens(ab()).indexed_tokens().map(<[Token]>::len), Some(2));
    assert!(Unknown.indexed_tokens().is_none());
}

#[test]
fn parser_info_helpers() {
    let sym = ParserInfo::symbol("fun");
    assert_eq!(sym.tokens(), toks(&["fun"]));
    assert_eq!(sym.first_tokens, FirstTokens::single("fun"));
    let arrow = ParserInfo::unicode_symbol("→", "->");
    assert_eq!(arrow.tokens(), toks(&["→", "->"]));
    assert_eq!(arrow.first_tokens, FirstTokens::Tokens(toks(&["→", "->"])));
    let at = ParserInfo::non_reserved_symbol("at", true);
    assert!(at.tokens().is_empty());
    assert_eq!(at.first_tokens, FirstTokens::Tokens(toks(&["at", "ident"])));
    assert_eq!(
        ParserInfo::atomic("num").first_tokens,
        FirstTokens::single("num")
    );
    // `p >> q`: tokens of p before those of q; first tokens of p.
    let seq = ParserInfo::andthen(&sym, &arrow);
    assert_eq!(seq.tokens(), toks(&["fun", "→", "->"]));
    assert_eq!(seq.first_tokens, FirstTokens::single("fun"));
    assert_eq!(
        ParserInfo::andthen(&ParserInfo::epsilon(), &sym).first_tokens,
        FirstTokens::single("fun")
    );
    let alt = ParserInfo::orelse(&sym, &arrow);
    assert_eq!(
        alt.first_tokens,
        FirstTokens::Tokens(toks(&["fun", "→", "->"]))
    );
    assert_eq!(
        ParserInfo::optional(&sym).first_tokens,
        FirstTokens::OptTokens(toks(&["fun"]))
    );
    assert_eq!(
        ParserInfo::no_first_token(&sym).first_tokens,
        FirstTokens::Unknown
    );
    assert_eq!(ParserInfo::no_first_token(&sym).tokens(), toks(&["fun"]));
    let comma = ParserInfo::symbol(",");
    assert_eq!(
        ParserInfo::sep_by(&sym, &comma).first_tokens,
        FirstTokens::Unknown
    );
    assert_eq!(
        ParserInfo::sep_by1(&sym, &comma).first_tokens,
        FirstTokens::single("fun")
    );
    assert_eq!(
        ParserInfo::sep_by1(&sym, &comma).tokens(),
        toks(&["fun", ","])
    );
    // Kinds.
    let node = ParserInfo::node(
        n("Lean.Parser.Term.fun"),
        &ParserInfo::node(n("inner"), &sym),
    );
    assert_eq!(node.kinds().len(), 2);
    assert!(node.kinds().contains(&n("inner")));
    assert_eq!(node.tokens(), toks(&["fun"]));
    assert_eq!(
        ParserInfo::andthen(&node, &ParserInfo::node(n("k3"), &comma))
            .kinds()
            .len(),
        3
    );
    assert!(ParserInfo::default().tokens().is_empty() && ParserInfo::default().kinds().is_empty());
}

#[test]
fn error_merge_and_message() {
    let e1 = ParserError {
        unexpected_tk: Syntax::mk_atom("x"),
        unexpected: "u1".into(),
        expected: vec!["b".into()],
    };
    let e2 = ParserError {
        unexpected_tk: Syntax::Missing,
        unexpected: String::new(),
        expected: vec!["a".into(), "b".into()],
    };
    let merged = e1.merge(&e2);
    assert!(
        merged.unexpected_tk.is_missing(),
        "the token of the second error wins"
    );
    assert_eq!(
        merged.unexpected, "u1",
        "an empty `unexpected` does not replace the first"
    );
    assert_eq!(merged.expected, ["b", "a", "b"]);
    assert_eq!(merged.to_string(), "u1; expected a or b");
    assert_eq!(e2.merge(&e1).unexpected, "u1");
    assert!(e2.merge(&e1).unexpected_tk.struct_eq(&Syntax::mk_atom("x")));
    assert_eq!(ParserError::expected("term").to_string(), "expected term");
    let three = ParserError {
        expected: vec!["c".into(), "a".into(), "b".into(), "a".into()],
        ..ParserError::default()
    };
    assert_eq!(three.to_string(), "expected a, b or c");
    assert_eq!(
        ParserError {
            unexpected: "unexpected end of input".into(),
            ..ParserError::default()
        }
        .to_string(),
        "unexpected end of input"
    );
    assert_eq!(ParserError::default().to_string(), "");
    // Equality ignores source information of the token.
    let with_info = Syntax::atom(
        crate::syntax::SourceInfo::original_token(
            BytePos::new(1),
            BytePos::new(2),
            BytePos::new(2),
        ),
        "x",
    );
    assert_eq!(
        e1,
        ParserError {
            unexpected_tk: with_info,
            ..e1.clone()
        }
    );
    assert_ne!(e1, e2);
}

#[test]
fn state_nodes_and_errors() {
    let mut s = ParserState::new("abc", BytePos::ZERO);
    s.push_syntax(Syntax::mk_atom("a"));
    s.push_syntax(Syntax::mk_atom("b"));
    s.mk_node(n("k"), 0);
    assert_eq!(s.stack_size(), 1);
    assert_eq!(s.stx_stack.back().map(Syntax::get_num_args), Some(2));
    // An error with nothing pushed gives `missing`, not an empty node.
    s.set_error(ParserError::expected("x"));
    s.mk_node(n("k2"), 1);
    assert!(s.stx_stack.back().is_some_and(Syntax::is_missing));
    // An error with something pushed gives a node.
    s.push_syntax(Syntax::mk_atom("c"));
    s.mk_node(n("k3"), 1);
    assert_eq!(s.stx_stack.back().map(Syntax::get_num_args), Some(2));
    s.restore(1, BytePos::new(1));
    assert!(!s.has_error() && s.stack_size() == 1 && s.pos == BytePos::new(1));
    // A trailing node takes the left-hand side below the start.
    s.push_syntax(Syntax::mk_atom("+"));
    s.push_syntax(Syntax::mk_atom("d"));
    s.mk_trailing_node(n("add"), 1);
    assert_eq!(s.stack_size(), 1);
    assert_eq!(s.stx_stack.back().map(Syntax::get_num_args), Some(3));
    // Error constructors.
    s.mk_error("term");
    assert_eq!(
        s.error_msg.as_ref().map(ToString::to_string).as_deref(),
        Some("expected term")
    );
    assert!(s.stx_stack.back().is_some_and(Syntax::is_missing));
    s.restore(1, BytePos::new(1));
    s.mk_eoi_error(vec!["x".into()]);
    assert_eq!(
        s.error_msg.as_ref().map(ToString::to_string).as_deref(),
        Some("unexpected end of input; expected x")
    );
    s.restore(1, BytePos::new(1));
    s.mk_error_at("y", BytePos::new(3), Some(0));
    assert_eq!((s.pos, s.stack_size()), (BytePos::new(3), 1));
    assert_eq!(s.all_errors().len(), 1);
    s.restore(0, BytePos::ZERO);
    assert!(s.all_errors().is_empty());
}

#[test]
fn unexpected_token_error_and_merging() {
    let mut s = ParserState::new("a + b", BytePos::new(3));
    let plus = Syntax::atom(
        crate::syntax::SourceInfo::original_token(
            BytePos::new(2),
            BytePos::new(3),
            BytePos::new(4),
        ),
        "+",
    );
    s.push_syntax(plus);
    s.mk_unexpected_token_error("term", BytePos::ZERO);
    assert_eq!(s.pos, BytePos::new(2), "back to the start of the token");
    assert!(s.stx_stack.back().is_some_and(Syntax::is_missing));
    let first = s.error_msg.clone().expect("an error was set");
    assert_eq!(first.unexpected_tk.get_atom_val(), "+");
    // Merging with an equal error keeps it; with another error, the old one comes first.
    s.merge_errors(0, &first);
    assert_eq!(s.error_msg.as_ref().map(|e| e.expected.len()), Some(1));
    assert_eq!(s.stack_size(), 0);
    s.merge_errors(0, &ParserError::expected("command"));
    assert_eq!(
        s.error_msg.as_ref().map(|e| e.expected.clone()),
        Some(vec!["command".to_owned(), "term".to_owned()])
    );
    // No error: nothing happens.
    let mut ok = ParserState::new("", BytePos::ZERO);
    ok.push_syntax(Syntax::Missing);
    ok.merge_errors(0, &first);
    assert!(!ok.has_error() && ok.stack_size() == 1);
    // An empty stack: Lean's fallback values.
    let mut empty = ParserState::new("", BytePos::new(7));
    empty.mk_unexpected_token_error("x", BytePos::ZERO);
    assert_eq!((empty.pos, empty.stack_size()), (BytePos::ZERO, 1));
}

#[test]
fn cache_runs_once_and_hides_the_stack() {
    let calls = Arc::new(AtomicUsize::new(0));
    let seen = Arc::new(AtomicUsize::new(99));
    let (calls2, seen2) = (calls.clone(), seen.clone());
    let inner: ParserFn = Arc::new(move |_c: &ParserContext, s: &mut ParserState| {
        calls2.fetch_add(1, Ordering::SeqCst);
        seen2.store(s.stack_size(), Ordering::SeqCst);
        s.push_syntax(Syntax::mk_atom("r"));
        s.pos = s.pos.offset_by(1);
        s.lhs_prec = 7;
    });
    let cached = with_cache_fn(n("term"), inner);
    let c = context("abc", TestEnv::default());
    let mut s = ParserState::new("abc", BytePos::ZERO);
    s.push_syntax(Syntax::mk_atom("before"));
    cached(&c, &mut s);
    assert_eq!(
        seen.load(Ordering::SeqCst),
        0,
        "the stack is hidden inside the cached parser"
    );
    assert_eq!((s.stack_size(), s.pos, s.lhs_prec), (2, BytePos::new(1), 7));
    // The same key again: a hit.
    s.restore(1, BytePos::ZERO);
    s.lhs_prec = 0;
    cached(&c, &mut s);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!((s.stack_size(), s.pos, s.lhs_prec), (2, BytePos::new(1), 7));
    // Another position, or another cacheable context: a miss.
    cached(&c, &mut s);
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    s.restore(1, BytePos::ZERO);
    let deeper = adapt_cacheable_context_fn(
        |cc| CacheableParserContext {
            prec: 5,
            ..cc.clone()
        },
        cached.clone(),
    );
    deeper(&c, &mut s);
    assert_eq!(calls.load(Ordering::SeqCst), 3);
    // An uncacheable change empties the parser cache for its extent and restores it afterwards.
    s.restore(1, BytePos::ZERO);
    let entries = s.cache.parser_cache.len();
    let changed = adapt_uncacheable_context_fn(
        |core| ParserContextCore {
            module: ParserModuleContext {
                curr_namespace: Name::mk_simple("N"),
                ..core.module.clone()
            },
            ..core.clone()
        },
        cached.clone(),
    );
    changed(&c, &mut s);
    assert_eq!(
        calls.load(Ordering::SeqCst),
        4,
        "no hit under a changed uncacheable context"
    );
    assert_eq!(
        s.cache.parser_cache.len(),
        entries,
        "what was cached inside is dropped"
    );
    s.restore(1, BytePos::ZERO);
    cached(&c, &mut s);
    assert_eq!(calls.load(Ordering::SeqCst), 4, "the outer cache is back");
}

#[test]
fn context_is_changed_through_the_adaptors() {
    let observed = Arc::new(AtomicUsize::new(0));
    let observed2 = observed.clone();
    let probe: ParserFn = Arc::new(move |c: &ParserContext, _s: &mut ParserState| {
        let value = c.cacheable.prec as usize * 1000
            + c.cacheable.quot_depth * 100
            + c.tokens.len() * 10
            + c.module.open_decls.len();
        observed2.store(value, Ordering::SeqCst);
    });
    let mut env = TestEnv::default();
    env.tokens.insert("a");
    env.scoped.insert(n("Foo"), vec!["b", "c"]);
    let c = context("x", env);
    let mut s = ParserState::new("x", BytePos::ZERO);
    probe(&c, &mut s);
    assert_eq!(observed.load(Ordering::SeqCst), 10);
    let inner = adapt_cacheable_context_fn(
        |cc| CacheableParserContext {
            prec: 3,
            quot_depth: cc.quot_depth + 1,
            ..cc.clone()
        },
        probe.clone(),
    );
    inner(&c, &mut s);
    assert_eq!(observed.load(Ordering::SeqCst), 3110);
    // `open Foo in`: scoped entries activated, token table replaced with the environment.
    let opened = adapt_uncacheable_context_fn(
        |core| {
            let ns = Name::mk_simple("Foo");
            let env = core
                .module
                .env
                .activate_scoped(&ns)
                .unwrap_or_else(|| core.module.env.clone());
            let tokens = env.token_table();
            let module = ParserModuleContext {
                env,
                ..core.module.push_open_decl(OpenDecl::Simple {
                    ns,
                    except: Vec::new(),
                })
            };
            ParserContextCore {
                module,
                tokens,
                ..core.clone()
            }
        },
        probe.clone(),
    );
    opened(&c, &mut s);
    assert_eq!(observed.load(Ordering::SeqCst), 31);
    probe(&c, &mut s);
    assert_eq!(
        observed.load(Ordering::SeqCst),
        10,
        "the outer context is unchanged"
    );
    assert_eq!(
        c.set_end_pos(BytePos::new(99)).input.end_pos(),
        BytePos::new(1)
    );
    assert_eq!(c.set_end_pos(BytePos::ZERO).input.end_pos(), BytePos::ZERO);
}

#[test]
fn input_context_characters() {
    let input = InputContext::new("aβ", "f.lean");
    assert_eq!(input.get(BytePos::ZERO), 'a');
    assert_eq!(input.get(BytePos::new(1)), 'β');
    assert_eq!(
        input.get(BytePos::new(2)),
        'A',
        "inside a character: Lean's default character"
    );
    assert_eq!(input.get(BytePos::new(3)), 'A', "at the end");
    assert_eq!(input.get_opt(BytePos::new(3)), None);
    assert_eq!(input.next(BytePos::new(1)), BytePos::new(3));
    assert_eq!(input.next(BytePos::new(3)), BytePos::new(4));
    assert!(input.at_end(BytePos::new(3)) && !input.at_end(BytePos::new(2)));
    assert_eq!(input.extract(BytePos::new(1), BytePos::new(3)), "β");
    assert_eq!(input.extract(BytePos::new(2), BytePos::new(1)), "");
    assert_eq!(input.get_next(BytePos::new(0)), 'β');
    assert_eq!(
        input.get_next(BytePos::new(1)),
        'A',
        "after the last character"
    );
    let short = input.with_end_pos(BytePos::new(1));
    assert!(short.at_end(BytePos::new(1)));
    assert_eq!(
        short.get(BytePos::new(1)),
        'β',
        "the text is not cut, only its end is moved"
    );
    assert_eq!(short.file_map().positions().len(), 2);
    assert_eq!((input.file_name(), input.input_string()), ("f.lean", "aβ"));
}

#[test]
fn token_map_and_options() {
    let mut map: TokenMap<u32> = TokenMap::new();
    map.insert(n("fun"), 1);
    map.insert(n("fun"), 2);
    map.insert(n("let"), 3);
    assert_eq!(map.get(&n("fun")), [2, 1], "newest first");
    assert!(map.get(&n("x")).is_empty() && map.contains_key(&n("let")));
    assert_eq!((map.len(), map.iter().count()), (2, 2));
    let options = Options::new();
    let verso = n("doc.verso");
    assert!(!options.get_bool(&verso, false) && options.is_empty());
    let set = options.set(verso.clone(), DataValue::OfBool(true));
    assert!(set.get_bool(&verso, false) && !options.get_bool(&verso, false));
    assert!(
        set.set(
            verso.clone(),
            DataValue::OfNat(crate::syntax::lit::Nat::from(1))
        )
        .get_bool(&verso, true),
        "not a Boolean: the default"
    );
    assert_eq!(set.get(&verso), Some(&DataValue::OfBool(true)));
    assert_eq!(set.iter().count(), 1);
    assert_eq!(
        OpenDecl::Simple {
            ns: n("A.B"),
            except: vec![n("x"), n("y")]
        }
        .to_string(),
        "A.B hiding [x, y]"
    );
    assert_eq!(
        OpenDecl::Explicit {
            id: n("f"),
            decl_name: n("A.f")
        }
        .to_string(),
        "f → A.f"
    );
    assert_eq!(
        (MAX_PREC, ARG_PREC, LEAD_PREC, MIN_PREC),
        (1024, 1023, 1022, 10)
    );
}

#[test]
fn namespace_resolution() {
    let env = TestEnv {
        namespaces: vec![n("A"), n("A.B"), n("A.B.C"), n("C"), n("X.C"), n("Y.C")],
        ..TestEnv::default()
    };
    let none: &[OpenDecl] = &[];
    // The innermost enclosing namespace wins.
    assert_eq!(
        env.resolve_namespace(&n("A.B"), none, &n("C")),
        [n("A.B.C")]
    );
    assert_eq!(env.resolve_namespace(&n("A"), none, &n("C")), [n("C")]);
    assert_eq!(
        env.resolve_namespace(&n("A"), none, &n("B.C")),
        [n("A.B.C")]
    );
    assert_eq!(
        env.resolve_namespace(&Name::anonymous(), none, &n("_root_.C")),
        [n("C")]
    );
    assert!(env
        .resolve_namespace(&n("A.B"), none, &n("Nope"))
        .is_empty());
    // Open declarations add their own readings, in list order, unless hidden.
    let open = [
        OpenDecl::Simple {
            ns: n("Y"),
            except: Vec::new(),
        },
        OpenDecl::Explicit {
            id: n("C"),
            decl_name: n("Z.C"),
        },
        OpenDecl::Simple {
            ns: n("X"),
            except: vec![n("C")],
        },
        OpenDecl::Simple {
            ns: n("X"),
            except: Vec::new(),
        },
    ];
    assert_eq!(
        env.resolve_namespace(&n("A.B"), &open, &n("C")),
        [n("A.B.C"), n("Y.C"), n("X.C")]
    );
    assert_eq!(
        env.resolve_parser_name(&Name::anonymous(), none, &Syntax::mk_ident(n("term"))),
        []
    );
    assert!(env
        .eval_parser_const(&n("p"))
        .is_err_and(|e| e.to_string() == "unknown parser constant 'p'"));
    assert!(env.category(&n("term")).is_none() && env.category_names().is_empty());
    assert!(
        !env.is_syntax_node_kind(&n("k"))
            && env.alias(&n("many")).is_none()
            && !env.contains_parser_const(&n("p"))
    );
}

/// `String.Pos.Raw.extract`, `InputContext.substring` and `getNext` on the cases where real Lean
/// showed the behaviour (token oracle, `tests/fixtures/token_fixture.out`).
#[test]
fn extract_and_substring_follow_lean() {
    // w8b-cache #16: "αβ" with endPos 1 (inside `α`). The identifier reader stops after `α` (2);
    // its raw text is `(c.substring 0 2).toString`, clipped to 1, which is inside `α`: Lean's
    // extract gives the rest of the text, "αβ". The name part is `extract 0 2` = "α". The
    // trailing span 2 .. 2 is clipped to 2 .. 1.
    let short = InputContext::new("αβ", "<test>").with_end_pos(BytePos::new(1));
    assert_eq!(short.substring_text(BytePos::new(0), BytePos::new(2)), "αβ");
    assert_eq!(short.extract(BytePos::new(0), BytePos::new(1)), "αβ");
    assert_eq!(short.extract(BytePos::new(0), BytePos::new(2)), "α");
    assert_eq!(
        short.substring(BytePos::new(2), BytePos::new(2)),
        Span::new(BytePos::new(2), BytePos::new(1))
    );
    // Start inside a character, at or past the end, or after stop: empty.
    assert_eq!(short.extract(BytePos::new(1), BytePos::new(4)), "");
    assert_eq!(short.extract(BytePos::new(4), BytePos::new(9)), "");
    assert_eq!(short.extract(BytePos::new(2), BytePos::new(2)), "");
    // Stop past the end of the text: the rest of the text.
    assert_eq!(short.extract(BytePos::new(2), BytePos::new(9)), "β");
    // w8b-trivia #19: "a /-": the unterminated comment leaves the position at 5, one past the
    // end; the trailing span of `a` is 1 .. 5 clipped to 1 .. 4.
    let input = InputContext::new("a /-", "<test>");
    assert_eq!(
        input.substring(BytePos::new(1), BytePos::new(5)),
        Span::new(BytePos::new(1), BytePos::new(4))
    );
    assert_eq!(
        input.substring_text(BytePos::new(1), BytePos::new(5)),
        " /-"
    );
    assert_eq!(input.get_next(BytePos::new(3)), 'A', "getNext past the end");
}

/// `withNamespaces` (W8 gatekeeper, R10 (1)): the identifiers of an inner `open` resolve one
/// after the other against the open declarations extended so far; `openSimple` pushes them,
/// `openScoped` only activates, `openHiding` does nothing at parse time.
#[test]
fn parse_time_open_resolves_in_order() {
    let ns = |s: &str| Name::dotted(s);
    let namespaces = [ns("A"), ns("A.B"), ns("C")];
    let is_ns = |n: &Name| namespaces.contains(n);
    let ids = |names: &[&str]| {
        Syntax::mk_node(
            crate::syntax::kinds::null().clone(),
            names.iter().map(|n| Syntax::mk_ident(ns(n))).collect(),
        )
    };
    let simple = Syntax::mk_node(ns("Lean.Parser.Command.openSimple"), vec![ids(&["A", "B"])]);
    let (decls, activated) = parse_time_open(&simple, &is_ns, &Name::anonymous(), &[]);
    assert_eq!(activated, vec![ns("A"), ns("A.B")]);
    assert_eq!(
        decls,
        vec![
            OpenDecl::Simple {
                ns: ns("A.B"),
                except: vec![]
            },
            OpenDecl::Simple {
                ns: ns("A"),
                except: vec![]
            },
        ]
    );
    let scoped = Syntax::mk_node(
        ns("Lean.Parser.Command.openScoped"),
        vec![Syntax::mk_atom("scoped"), ids(&["C"])],
    );
    let (decls, activated) = parse_time_open(&scoped, &is_ns, &Name::anonymous(), &[]);
    assert_eq!((decls, activated), (vec![], vec![ns("C")]));
    let hiding = Syntax::mk_node(
        ns("Lean.Parser.Command.openHiding"),
        vec![
            Syntax::mk_ident(ns("A")),
            Syntax::mk_atom("hiding"),
            ids(&["x"]),
        ],
    );
    assert_eq!(
        parse_time_open(&hiding, &is_ns, &Name::anonymous(), &[]),
        (vec![], vec![])
    );
}

/// `mkInputContext` (`Lean/Parser/Extension.lean:527-545`). Expected, written before the first
/// run from Lean's definition: the text is `crlfToLf` of the input; the end is the position
/// with the same line and column in the normalized text; without normalization nothing
/// changes; a lone carriage return stays.
#[test]
fn mk_input_context_normalizes_line_endings() {
    let input = "a\r\nb\r\nc";
    // The whole text: line 3, column 1 is byte 5 of "a\nb\nc".
    let whole = InputContext::mk_input_context(input, "<input>", true, None);
    assert_eq!(whole.input_string(), "a\nb\nc");
    assert_eq!(whole.end_pos(), BytePos::new(5));
    assert_eq!(whole.file_name(), "<input>");
    // An end at `b` (byte 3: line 2, column 0) and after it (byte 4: line 2, column 1).
    for (end, mapped) in [(3, 2), (4, 3), (0, 0), (7, 5)] {
        let ictx = InputContext::mk_input_context(input, "<input>", true, Some(BytePos::new(end)));
        assert_eq!(ictx.input_string(), "a\nb\nc");
        assert_eq!(ictx.end_pos(), BytePos::new(mapped), "end {end}");
    }
    // An end past the text is the end of the text.
    let past = InputContext::mk_input_context(input, "<input>", true, Some(BytePos::new(99)));
    assert_eq!(past.end_pos(), BytePos::new(5));
    // Without normalization: `InputContext.mk` with the given end.
    let raw = InputContext::mk_input_context(input, "<input>", false, Some(BytePos::new(4)));
    assert_eq!(raw.input_string(), input);
    assert_eq!(raw.end_pos(), BytePos::new(4));
    // No `\r\n`: the text and the end as given; a lone `\r` is kept.
    let plain = InputContext::mk_input_context("a\rb\nc", "<input>", true, Some(BytePos::new(3)));
    assert_eq!(plain.input_string(), "a\rb\nc");
    assert_eq!(plain.end_pos(), BytePos::new(3));
}
