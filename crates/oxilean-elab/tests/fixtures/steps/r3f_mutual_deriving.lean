mutual
  inductive Even : Nat → Prop where
    | zero : Even Nat.zero
    | succ {n : Nat} : Odd n → Even (Nat.succ n)
  inductive Odd : Nat → Prop where
    | succ {n : Nat} : Even n → Odd (Nat.succ n)
end

theorem even_zero : Even Nat.zero := Even.zero

structure Pt where
  a : Nat
  b : Nat

deriving instance Repr for Pt

theorem pt_eq (p : Pt) : p = p := rfl

theorem after (p : Prop) (hp : p) : p := hp
