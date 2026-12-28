//! Unit tests of the `name` module with inputs of their own. The comparison with real Lean is in
//! `tests/name_lean.rs`.

use super::*;
use std::collections::{BTreeSet, HashSet};

fn n(text: &str) -> Name {
    Name::dotted(text)
}

#[test]
fn construction_and_view() {
    let name = Name::mk_num(&Name::mk_str(&Name::anonymous(), "_uniq"), 231);
    match name.view() {
        NameView::Num(prefix, 231) => assert!(prefix.eq_str("_uniq")),
        other => panic!("unexpected view {other:?}"),
    }
    assert!(Name::anonymous().is_anonymous());
    assert!(Name::default().is_anonymous());
    assert_eq!(
        Name::from_parts(&["Lean", "Meta", "run"]),
        n("Lean.Meta.run")
    );
    assert_eq!(n("a.b.c").get_num_parts(), 3);
    assert_eq!(
        n("a.b").components(),
        vec![NameComponent::Str("a"), NameComponent::Str("b")]
    );
    assert_eq!(n("a.b.c").get_prefix(), n("a.b"));
    assert_eq!(n("a.b.c").get_root(), n("a"));
    assert_eq!(n("a.b.c").last_str(), Some("c"));
    assert_eq!(Name::mk_num(&n("a"), 1).last_str(), None);
    assert!(n("a").is_atomic() && !n("a.b").is_atomic());
}

#[test]
fn mk_simple_does_not_split() {
    let simple = Name::mk_simple("a.b");
    assert_ne!(simple, n("a.b"));
    assert_eq!(simple.get_num_parts(), 1);
    assert_eq!(simple.to_string(), "«a.b»");
}

#[test]
fn equality_hash_and_sharing() {
    let a = n("Lean.Parser.Term.app");
    let b = Name::from_parts(&["Lean", "Parser", "Term", "app"]);
    assert_eq!(a, b);
    assert!(!a.ptr_eq(&b));
    assert!(a.ptr_eq(&a.clone()));
    assert_eq!(a.hash_value(), b.hash_value());
    // A string component "1" and a numeric component 1 are different names.
    assert_ne!(Name::mk_str(&n("a"), "1"), Name::mk_num(&n("a"), 1));
    let set: HashSet<Name> = [a.clone(), b, n("x")].into_iter().collect();
    assert_eq!(set.len(), 2);
    assert!(set.contains(&a));
}

#[test]
fn order_is_lean_cmp() {
    // A numeric last component is smaller than a string one, whatever the prefixes.
    assert!(Name::mk_num(&n("z"), 1) < n("a.b"));
    assert!(Name::anonymous() < n("a"));
    assert!(n("a.b") < n("a.c"));
    // Prefixes are compared first, also when they differ in length: `b` (prefix anonymous) is
    // smaller than `a.z` (prefix `a`). The order is not the lexicographic order of the texts.
    assert!(n("b") < n("a.z"));
    let sorted: BTreeSet<Name> = [n("b"), n("a.z"), n("a"), Name::anonymous()]
        .into_iter()
        .collect();
    let texts: Vec<String> = sorted.iter().map(Name::to_string).collect();
    assert_eq!(texts, ["[anonymous]", "a", "b", "a.z"]);
    // quick_cmp is a total order consistent with equality.
    assert_eq!(
        n("a.b").quick_cmp(&Name::from_parts(&["a", "b"])),
        std::cmp::Ordering::Equal
    );
    assert_ne!(n("a.b").quick_cmp(&n("a.c")), std::cmp::Ordering::Equal);
    assert_eq!(
        n("a.b").quick_cmp(&n("a.c")),
        n("a.c").quick_cmp(&n("a.b")).reverse()
    );
}

#[test]
fn to_string_escaping() {
    assert_eq!(Name::anonymous().to_string(), "[anonymous]");
    assert_eq!(
        n("Lean.Parser.Term.app").to_string(),
        "Lean.Parser.Term.app"
    );
    assert_eq!(Name::mk_simple("term_+_").to_string(), "«term_+_»");
    assert_eq!(Name::mk_simple("").to_string(), "«»");
    assert_eq!(Name::mk_simple("12").to_string(), "«12»");
    assert_eq!(Name::mk_num(&Name::anonymous(), 12).to_string(), "12");
    // No escaped form exists for a component containing `»`.
    assert_eq!(Name::mk_simple("a»b").to_string(), "a»b");
    // Inaccessible names, macro scopes and pseudo-syntax are printed without escaping.
    assert_eq!(
        Name::mk_str(&Name::mk_simple("a b"), "x✝").to_string(),
        "a b.x✝"
    );
    assert_eq!(Name::mk_simple("#eval").to_string(), "#eval");
    assert_eq!(Name::mk_simple("_").to_string(), "_");
    let scoped = add_macro_scope(&n("M"), &Name::mk_simple("a b"), 3);
    assert_eq!(scoped.to_string(), "a b._@.M._hyg.3");
    assert_eq!(Name::mk_simple("a b").to_string_with(false), "a b");
    assert_eq!(format!("{:?}", n("a.b")), "`a.b");
}

#[test]
fn to_string_with_token_escapes_tokens() {
    let is_token = |s: &str| s == "fun" || s == "a.end";
    assert_eq!(
        Name::mk_simple("fun").to_string_with_token(true, &is_token),
        "«fun»"
    );
    assert_eq!(n("a.end").to_string_with_token(true, &is_token), "a.«end»");
    assert_eq!(n("a.fun").to_string_with_token(true, &is_token), "a.fun");
    assert_eq!(
        Name::mk_simple("fun").to_string_with_token(false, &is_token),
        "fun"
    );
}

#[test]
fn escape_part_cases() {
    assert_eq!(escape_part("abc", false).as_deref(), Some("abc"));
    assert_eq!(escape_part("abc", true).as_deref(), Some("«abc»"));
    assert_eq!(escape_part("a b", false).as_deref(), Some("«a b»"));
    assert_eq!(escape_part("", false).as_deref(), Some("«»"));
    assert_eq!(escape_part("a»", false), None);
}

#[test]
fn lean_reader() {
    assert_eq!(Name::from_lean_string("a.b"), Ok(n("a.b")));
    assert_eq!(
        Name::from_lean_string("«a.b».c"),
        Ok(Name::mk_str(&Name::mk_simple("a.b"), "c"))
    );
    assert_eq!(
        Name::from_lean_string("a.007"),
        Ok(Name::mk_num(&n("a"), 7))
    );
    // Not a name: the anonymous name, as in Lean.
    for bad in [
        "",
        ".",
        "a.",
        ".a",
        "a b",
        "«a",
        "12ab",
        "[anonymous]",
        "a-b",
    ] {
        assert_eq!(
            Name::from_lean_string(bad),
            Ok(Name::anonymous()),
            "input {bad:?}"
        );
    }
    assert_eq!(
        Name::from_lean_string("a.99999999999999999999999"),
        Err(NameError::NumeralTooLarge(
            "99999999999999999999999".to_owned()
        ))
    );
    assert_eq!(
        split_name_lit("foo.bla.«bo.o»"),
        vec!["foo", "bla", "«bo.o»"]
    );
    assert!(split_name_lit("foo..bla").is_empty());
}

#[test]
fn display_reader_round_trips() {
    let private = Name::mk_str(&Name::mk_num(&n("_private.Lean.Parser.Basic"), 0), "f");
    let cases = [
        Name::anonymous(),
        n("Lean.Parser.Term.app"),
        Name::mk_simple("term_+_"),
        Name::mk_simple("a.b"),
        Name::mk_simple(""),
        Name::mk_str(&n("a"), ""),
        Name::mk_simple("12"),
        Name::mk_simple("[anonymous]"),
        Name::mk_num(&Name::anonymous(), 5),
        private,
        add_macro_scope(&n("Mod.A"), &n("foo"), 1),
        Name::mk_simple("a»b"),
        Name::mk_str(&Name::mk_simple("«a"), "b»"),
        Name::mk_simple("#eval"),
        Name::mk_simple("x✝"),
    ];
    for name in cases {
        let text = name.to_string();
        assert_eq!(Name::from_display(&text), Ok(name.clone()), "text {text:?}");
        assert!(name.display_round_trips());
    }
    // Documented limits: printed unescaped, read differently.
    let lossy = [
        Name::mk_simple("a.b»"),
        Name::mk_str(&Name::mk_simple("a.b"), "x✝"),
        Name::mk_str(&Name::mk_simple("#x"), "12"),
    ];
    for name in lossy {
        assert!(!name.display_round_trips(), "{:?}", name.to_string());
    }
    // The reader is total on odd texts.
    assert_eq!(Name::from_display(""), Ok(Name::mk_simple("")));
    assert_eq!(Name::from_display("a."), Ok(Name::mk_str(&n("a"), "")));
    assert_eq!(Name::from_display("«a»b"), Ok(Name::mk_simple("«a»b")));
    assert!(Name::from_display("a.99999999999999999999999").is_err());
}

#[test]
fn serde_forms() {
    let plain = n("Lean.Parser.Term.app");
    assert_eq!(
        serde_json::to_string(&plain).expect("serialize"),
        "\"Lean.Parser.Term.app\""
    );
    let escaped = Name::mk_str(&n("Lean"), "term_+_");
    assert_eq!(
        serde_json::to_string(&escaped).expect("serialize"),
        "\"Lean.«term_+_»\""
    );
    let lossy = Name::mk_str(&Name::mk_simple("a.b»"), "c");
    let json = serde_json::to_string(&lossy).expect("serialize");
    assert_eq!(json, "[\"a.b»\",\"c\"]");
    for name in [
        plain,
        escaped,
        lossy,
        Name::anonymous(),
        Name::mk_num(&n("a"), 3),
    ] {
        let json = serde_json::to_string(&name).expect("serialize");
        let back: Name = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back, name, "json {json}");
    }
    let from_array: Name =
        serde_json::from_str("[\"_private\",\"M\",0,\"f\"]").expect("array form");
    assert_eq!(from_array.to_string(), "_private.M.0.f");
}

#[test]
fn append_and_macro_scopes() {
    assert_eq!(n("a.b").append(&n("c")), n("a.b.c"));
    assert_eq!(Name::anonymous().append(&n("c")), n("c"));
    assert_eq!(n("a").append(&Name::anonymous()), n("a"));
    let scoped = add_macro_scope(&n("Mod"), &n("foo"), 1);
    assert!(scoped.has_macro_scopes());
    assert_eq!(scoped.erase_macro_scopes(), n("foo"));
    // The scopes stay at the end.
    assert_eq!(scoped.append(&n("b")).to_string(), "foo.b._@.Mod._hyg.1");
    assert_eq!(n("b").append(&scoped).to_string(), "b.foo._@.Mod._hyg.1");
    // Lean panics here and continues with the anonymous name.
    assert_eq!(scoped.append(&scoped), Name::anonymous());
    // `joined` tells that case from a name that is anonymous for another reason.
    assert_eq!(scoped.joined(&scoped), None);
    let nothing = Name::anonymous();
    assert_eq!(nothing.joined(&nothing), Some(Name::anonymous()));
    assert_eq!(scoped.joined(&n("b")), Some(scoped.append(&n("b"))));
    assert_eq!(n("b").joined(&scoped), Some(n("b").append(&scoped)));
    let view = scoped.extract_macro_scopes();
    assert_eq!(
        (view.name.clone(), view.ctx.clone(), view.scopes.clone()),
        (n("foo"), n("Mod"), vec![1])
    );
    assert_eq!(view.review(), scoped);
    assert_eq!(scoped.append_after("_x").to_string(), "foo_x._@.Mod._hyg.1");
}

#[test]
fn prefix_and_suffix_operations() {
    assert!(n("a.b").is_prefix_of(&n("a.b.c")));
    assert!(n("a.b").is_prefix_of(&n("a.b")));
    assert!(Name::anonymous().is_prefix_of(&n("a")));
    assert!(!n("a.b.c").is_prefix_of(&n("a.b")));
    assert!(!n("b").is_prefix_of(&n("a.b")));
    assert!(n("b.c").is_suffix_of(&n("a.b.c")));
    assert!(!n("a.b").is_suffix_of(&n("a.b.c")));
    assert_eq!(n("a.b.c").replace_prefix(&n("a.b"), &n("x")), n("x.c"));
    assert_eq!(n("a.b.c").replace_prefix(&n("z"), &n("x")), n("a.b.c"));
    assert_eq!(
        n("_root_.a").replace_prefix(&n("_root_"), &Name::anonymous()),
        n("a")
    );
    assert_eq!(n("a.b.c").erase_suffix(&n("b.c")), Some(n("a")));
    assert_eq!(n("a.b.c").erase_suffix(&n("x")), None);
    assert_eq!(n("a.b").update_prefix(&n("x.y")), n("x.y.b"));
    assert_eq!(n("a").append_index_after(7), n("a_7"));
    assert_eq!(n("a.b").append_before("p_"), n("a.p_b"));
    assert!(n("a._b").is_internal() && !n("a.b").is_internal());
    assert!(Name::mk_num(&n("a"), 1).has_num() && !n("a").has_num());
}

#[test]
fn character_classes() {
    assert!(is_id_first('a') && is_id_first('_') && is_id_first('α') && is_id_first('ℕ'));
    assert!(!is_id_first('λ') && !is_id_first('Π') && !is_id_first('Σ') && !is_id_first('1'));
    assert!(
        is_id_rest('1')
            && is_id_rest('\'')
            && is_id_rest('!')
            && is_id_rest('?')
            && is_id_rest('₁')
    );
    assert!(!is_id_rest('-') && !is_id_rest('.') && !is_id_rest('×') && !is_id_rest('÷'));
    assert!(is_sub_script_alnum('ₐ') && is_numeric_subscript('₀') && !is_numeric_subscript('ₐ'));
    assert!(is_greek('λ') && is_letter_like('é') && !is_letter_like('λ'));
    assert!(is_id_begin_escape('«') && is_id_end_escape('»'));
}
