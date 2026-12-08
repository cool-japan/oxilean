universe u v

def pairFst {α : Sort u} {β : Sort v} (a : α) (_b : β) : α := a

def tyId.{w} (α : Type w) : Type w := α

theorem refl_u {α : Sort u} (a : α) : a = a := rfl

example {α : Type u} (a : α) : a = a := rfl

theorem uses_pair : pairFst Nat.zero True.intro = Nat.zero := rfl

theorem no_universe (p : Prop) (hp : p) : p := hp

section
variable {γ : Type v}

theorem sec_refl (c : γ) : c = c := rfl
end

def sortTwo : Sort 2 := Prop
