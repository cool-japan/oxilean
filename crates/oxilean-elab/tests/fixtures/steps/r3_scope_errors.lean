namespace Geo

variable {α : Type} (xs : List α)

theorem len_self : xs.length = xs.length := by
  rfl

def nums : List Nat := [1, 2

theorem app_nil' : xs ++ [] = xs := List.append_nil xs

def dbl : Nat → Nat
  | 0 => 0
  | k + 1 => dbl k + 2

def pick : Bool → Nat
  | true => 1
  | false => 0

theorem and_swap (p q : Prop) (h : p ∧ q) : q ∧ p := by
  constructor
  · exact h.2
  · exact h.1

end Geo

section Tail

variable (p : Prop)

theorem keep_p (hp : p) : p := by
  exact hp
