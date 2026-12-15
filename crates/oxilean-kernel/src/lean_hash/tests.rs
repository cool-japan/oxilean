//! Unit tests of the Lean hash ports. The expected values are rows of Lean's own vectors
//! (`librarydump hash-vectors`, `elab-core/gate/hash/vectors.run1.tsv`, sha256 pinned by E0's
//! gate G-2); the full vector gate is `tests/lean_hash_vectors.rs` (ignored by default).

use super::expr::{APPROX_DEPTH_MAX, AUX_DEPTH_MASK};
use super::*;
use crate::bignat::BigNat;
use crate::{BinderInfo, Expr, Level, Literal, Name, Node};

#[test]
fn mix_rows() {
    // vectors.run1.tsv: `mix64 [0,0]`, `mix64 [0,11]`, `mix32 [0,0]`, `mix32 [0,11]`.
    assert_eq!(mix_hash(0, 0), 3_866_779_316_627_607_737);
    assert_eq!(mix_hash(0, 11), 10_067_447_881_416_919_396);
    assert_eq!(mix_hash32(0, 0), 3_864_292_196);
    assert_eq!(mix_hash32(0, 11), 3_685_151_330);
}

#[test]
fn string_rows() {
    // Every tail length of the 8-byte blocks is in the vector gate; these cover 0, 1 and 17.
    assert_eq!(string_hash(""), 9_877_294_847_684_254_529);
    assert_eq!(string_hash(" "), 2_005_922_715_127_769_938);
    assert_eq!(string_hash("abcdefghijklmnopq"), 10_292_012_499_202_201_976);
    assert_eq!(string_hash("  leading"), 3_847_384_908_622_860_651);
}

#[test]
fn name_rows_and_cell() {
    let nat = Name::str("Nat");
    assert_eq!(nat.lean_hash(), 11_442_535_297_760_353_691);
    let acc = Name::str("Acc").append_str("below").append_str("casesOn");
    assert_eq!(acc.lean_hash(), 2_445_524_236_845_669_372);
    let comps = ["Acc", "below", "casesOn"].map(name::NameComponentRef::Str);
    assert_eq!(name_hash_of_components(comps), acc.lean_hash());
    // A numeric component at or above 2^64 mixes 17 (Init/Prelude.lean:4916); vector row
    // `name ["x",18446744073709551616]`.
    let big = match BigNat::from_decimal_str("18446744073709551616") {
        Some(n) => n,
        None => panic!("decimal literal"),
    };
    let x_big = [
        name::NameComponentRef::Str("x"),
        name::NameComponentRef::Num(&big),
    ];
    assert_eq!(name_hash_of_components(x_big), 2_646_462_010_621_785_633);
    assert_eq!(Name::anonymous().lean_hash(), name::NAME_ANONYMOUS_HASH);
    // A numeric component mixes the number itself (Init/Prelude.lean:4916).
    let num = Name::str("_uniq").append_num(231);
    assert_eq!(num.lean_hash(), uniq_name_hash(231));
}

#[test]
fn level_rows() {
    let zero = Level::zero();
    let one = Level::succ(zero.clone());
    let u = Level::param(Name::str("u"));
    let v = Level::param(Name::str("v"));
    assert_eq!(zero.lean_hash(), 2221);
    assert_eq!(one.lean_hash(), 1_521_422_772);
    assert_eq!(u.lean_hash(), 2_600_233_236);
    assert_eq!(v.lean_hash(), 689_783_931);
    assert_eq!(Level::succ(u.clone()).lean_hash(), 2_271_366_212);
    assert_eq!(Level::max(u.clone(), v.clone()).lean_hash(), 2_593_170_388);
    assert_eq!(Level::imax(u.clone(), v.clone()).lean_hash(), 1_471_102_244);
    assert_eq!(Level::imax(u.clone(), zero).lean_hash(), 557_203_298);
    assert_eq!(
        Level::imax(Level::succ(u.clone()), Level::max(u, v)).lean_hash(),
        171_786_543
    );
}

#[test]
fn nat_and_literal_rows() {
    let two_64 = BigNat::from_decimal_str("18446744073709551616");
    let two_64 = match two_64 {
        Some(n) => n,
        None => panic!("decimal literal"),
    };
    // `nat` (Hashable Nat, n mod 2^64) and `literal_nat` (lean_nat_hash) differ at 2^64.
    assert_eq!(nat_hash(&two_64), 0);
    assert_eq!(nat_literal_hash(&two_64), 18_217_991_133_577_325_693);
    let big = BigNat::from_decimal_str("340282366920938463463374607431768211459");
    let big = match big {
        Some(n) => n,
        None => panic!("decimal literal"),
    };
    assert_eq!(nat_literal_hash(&big), 12_392_974_289_154_680_339);
    assert_eq!(nat_literal_hash(&BigNat::zero()), 0);
    assert_eq!(literal_hash(&Literal::nat(17)), 17);
    assert_eq!(literal_hash(&Literal::Str(String::new())), string_hash(""));
}

#[test]
fn list_rows() {
    assert_eq!(list_hash([1, 4, 7]), 14_359_613_758_481_304_369);
    assert_eq!(list_hash([]), list::LIST_HASH_SEED);
}

#[test]
fn expr_rows_of_nat() {
    // `expr_type` rows of `Nat` (Type = Sort 1), `Nat.zero` (Nat), `Nat.succ` (Nat → Nat).
    let nat = Expr::Const(Name::str("Nat"), vec![]);
    assert_eq!(
        Expr::Sort(Level::succ(Level::zero())).lean_hash(),
        3_931_117_990
    );
    assert_eq!(nat.lean_hash(), 421_340_980);
    let succ_ty = Expr::Pi(
        BinderInfo::Default,
        Name::str("n"),
        Node::new(nat.clone()),
        Node::new(nat),
    );
    assert_eq!(succ_ty.lean_hash(), 3_704_687_889);
    // Binder names and infos are not hashed (Lean/Expr.lean:500-507).
    let renamed = Expr::Pi(
        BinderInfo::Implicit,
        Name::str("m"),
        Node::new(Expr::Const(Name::str("Nat"), vec![])),
        Node::new(Expr::Const(Name::str("Nat"), vec![])),
    );
    assert_eq!(renamed.lean_hash(), succ_ty.lean_hash());
    assert_ne!(renamed.structural_hash(), succ_ty.structural_hash());
}

#[test]
fn approx_depth_and_data_word() {
    let leaf = Node::new(Expr::BVar(0));
    assert_eq!(leaf.approx_depth(), 0);
    assert!(!leaf.has_expr_mvar());
    assert!(!leaf.has_mvar());
    // lean_expr_mk_data: bvar idx has range idx + 1, all flags clear, depth 0.
    let data = leaf.lean_data();
    assert_eq!(data, Some(u64::from(leaf.lean_hash()) | (1u64 << 44)));
    let mut e = leaf;
    for _ in 0..300 {
        e = Node::new(Expr::App(e.clone(), e));
    }
    assert_eq!(e.approx_depth(), APPROX_DEPTH_MAX);
    assert_eq!(e.aux() & !AUX_DEPTH_MASK, 0);
    let lam = Node::new(Expr::Lam(
        BinderInfo::Default,
        Name::str("x"),
        Node::new(Expr::Sort(Level::param(Name::str("u")))),
        Node::new(Expr::FVar(crate::FVarId(3))),
    ));
    let data = match lam.lean_data() {
        Some(d) => d,
        None => panic!("range fits"),
    };
    assert_eq!((data >> 32) & 0xff, 1); // depth
    assert_eq!((data >> 40) & 1, 1); // hasFVar
    assert_eq!((data >> 41) & 1, 0); // hasExprMVar
    assert_eq!((data >> 42) & 1, 0); // hasLevelMVar
    assert_eq!((data >> 43) & 1, 1); // hasLevelParam
    assert_eq!(data >> 44, 0); // range
}

#[test]
fn ids_and_legacy_fvar() {
    // `hash (FVarId.mk n) = mixHash 0 (Name.hash n)` (derived Hashable); the legacy FVarId(i)
    // is the name `_uniq.<i>`.
    let n = Name::str("_uniq").append_num(5);
    assert_eq!(uniq_id_hash(5), id_hash(n.lean_hash()));
    assert_eq!(id_hash(n.lean_hash()), mix_hash(0, n.lean_hash()));
    let fvar = Expr::FVar(crate::FVarId(5));
    assert_eq!(
        fvar.lean_hash(),
        mix::to_u32(mix_hash(13, mix_hash(0, n.lean_hash())))
    );
    let lmvar = Level::mvar(crate::LevelMVarId(5));
    assert_eq!(
        lmvar.lean_hash(),
        mix::to_u32(mix_hash(2237, mix_hash(0, n.lean_hash())))
    );
}

#[test]
fn proj_and_let_and_lit() {
    // The arms by their formulas (Lean/Expr.lean:490-524); their values are gated by
    // G-HASH-KERNEL on every constant of Init and Std.
    let inner = Node::new(Expr::BVar(0));
    let proj = Expr::Proj(Name::str("Prod"), 1, inner.clone());
    let head = mix::to_u32(mix_hash(23, mix_hash(Name::str("Prod").lean_hash(), 1)));
    assert_eq!(proj.lean_hash(), mix_hash32(head, inner.lean_hash()));
    assert_eq!(proj.approx_depth(), 1);
    let let_e = Expr::Let(Name::str("x"), inner.clone(), inner.clone(), inner.clone());
    let h = inner.lean_hash();
    assert_eq!(
        let_e.lean_hash(),
        mix_hash32(mix_hash32(mix_hash32(37, h), h), h)
    );
    let lit = Expr::Lit(Literal::nat(42));
    assert_eq!(lit.lean_hash(), mix::to_u32(mix_hash(3, 42)));
}
