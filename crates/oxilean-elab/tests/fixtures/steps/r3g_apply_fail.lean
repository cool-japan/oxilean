theorem ap1 (P Q R : Nat → Prop) (h : ∀ n, P n → Q n) (a : Nat) : R a := by
  apply h

theorem ap2 (p q r s : Prop) (h : p → q → r) : s := by
  apply h

theorem ap3 (p q : Prop) (h : q) : p := by
  apply h

theorem ap4 (p q : Prop) : p ∨ q := by
  apply And.intro

theorem ap5 (p q r : Prop) (h : p → q) : r → p := by
  apply h

theorem ap6 (P : Nat → Prop) (h : ∀ {n : Nat}, P n → P (Nat.succ n)) : P 0 := by
  apply h

theorem ap7 (p q : Prop) (h : p ↔ q) (r : Prop) : r := by
  apply h

theorem ap8 (p q : Prop) (hp : p) (h : ∀ (x : Prop), x → x) : q → q := by
  apply h

theorem ap9 (p q : Prop) (h : ¬p) : q := by
  apply h

theorem ap10 (a b : Nat) (h : ∀ n : Nat, n = n) : a = b := by
  apply h

theorem ap11 (q : Prop) (h : ∀ (P : Prop), P → P) : q → q := by
  apply h _
  exact fun hq => hq
