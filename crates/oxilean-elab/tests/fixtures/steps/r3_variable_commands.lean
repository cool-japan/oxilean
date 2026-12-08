variable {α : Type} [Inhabited α]
example : α := default

variable (p q : Prop)
noncomputable def pickNat : Nat := 0

theorem pq (hp : p) (hq : q) : p ∧ q := by
  exact ⟨hp, hq⟩

variable (n : Nat)
private theorem n_self : n = n := rfl

variable {β : Type}
abbrev MyNat := Nat

variable (r : Prop)
set_option pp.all true in
theorem r_imp (hr : r) : r := by
  exact hr

variable (a b : Nat)
infixl:65 " +++ " => Nat.add

theorem ab_refl : a +++ b = a +++ b := rfl

namespace W
variable (s t : Prop)
example (hs : s) (ht : t) : t ∧ s := ⟨ht, hs⟩
end W
