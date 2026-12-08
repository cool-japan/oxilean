/-- A documented structure. -/
structure Doc where
  val : Nat
  deriving Repr

private inductive Hidden where
  | one
  | two

@[reducible] def Alias := Doc

class inductive Decidable2 (p : Prop) where
  | no (h : ¬p)
  | yes (h : p)

theorem uses_hidden (h : Hidden) : h = h := rfl

theorem uses_doc (d : Doc) : d.val = d.val := rfl

theorem plain (p q : Prop) (hp : p) (hq : q) : p ∧ q := ⟨hp, hq⟩
