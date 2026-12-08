def base (n : Nat) : Nat := n

mutual
  def isEven : Nat → Bool
    | 0 => true
    | n + 1 => isOdd n
  def isOdd : Nat → Bool
    | 0 => false
    | n + 1 => isEven n
end

theorem after_mutual (p : Prop) (hp : p) : p := by
  exact hp

inductive Color where
  | red
  | green

theorem color_refl (c : Color) : c = c := rfl
deriving instance Repr for Color

syntax "myzero" : term

macro_rules
  | `(myzero) => `(0)

theorem and_left (p q : Prop) (h : p ∧ q) : p := by
  exact h.1

universe u

theorem id_univ {α : Sort u} (a : α) : a = a := rfl

section Incl

variable (q : Prop) (hq : q)

include hq

theorem incl : q := by
  exact hq

omit hq

theorem last (r : Prop) (hr : r) : r := hr

end Incl
