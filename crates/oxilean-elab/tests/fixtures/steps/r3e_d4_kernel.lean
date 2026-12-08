theorem t1 (p q : Prop) (hp : p) (hq : q) : p ∧ q := And.intro hq hp

theorem t2 (p q r : Prop) (hp : p) (hq : q) (hr : r) : (p ∧ q) ∧ r := ⟨⟨hp, hr⟩, hr⟩

theorem t3 (p q : Prop) (hp : p) (hq : q) : q ∨ (p ∧ q) := Or.inr ⟨hq, hp⟩

theorem t4 (p q r : Prop) (f : p → q → r) (hp : p) (hq : q) : r := f hq hp

theorem t5 (P : Nat → Prop) (a b : Nat) (hb : P b) : ∃ n, P n := Exists.intro a hb

theorem t6 (p q : Prop) (f : p → q) : p ↔ q := Iff.intro f f

theorem t7 (p q : Prop) (hq : q) : p := hq

theorem t8 (p q : Prop) (hq : q) : p → p := fun _ => hq

theorem t9 (a b : Nat) (h : a = b) : a = a := h

theorem t10 (p q : Prop) (h : p ∨ q) (f : p → q) : q := h.elim f f

theorem good1 (p q : Prop) (hp : p) (hq : q) : p ∧ q := And.intro hp hq

def d1 (n : Nat) : Prop := n

def d2 (f : Nat → Nat) : Nat := f

theorem good2 (p q r : Prop) (f : p → q → r) (hp : p) (hq : q) : r := f hp hq
