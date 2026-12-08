inductive Vec (α : Type) : Nat → Type where
  | nil : Vec α Nat.zero
  | cons {n : Nat} : α → Vec α n → Vec α (Nat.succ n)

def Vec.head {α : Type} {n : Nat} : Vec α (Nat.succ n) → α
  | .cons a _ => a

theorem vec_nil_eq {α : Type} : (Vec.nil : Vec α Nat.zero) = Vec.nil := rfl

structure Wrapper (α : Type) where
  inner : α

def Wrapper.get {α : Type} (w : Wrapper α) : α := w.inner

theorem get_mk {α : Type} (a : α) : (Wrapper.mk a).get = a := rfl
