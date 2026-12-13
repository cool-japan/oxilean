-- every attribute an `N` row of the door table (expected: known, Lean's trees)
@[inline] def f (n : Nat) : Nat := n + 1
@[reducible] def T := Nat
@[simp] theorem f_eq (n : Nat) : f n = n + 1 := rfl
class C (α : Type) where c : α
@[instance] def cNat : C Nat := ⟨0⟩
@[ext] structure P where
  a : Nat
  b : Nat
def toInt (n : Nat) : Int := n
attribute [coe] toInt
@[norm_cast] theorem toInt_eq (n : Nat) : toInt n = (n : Int) := rfl
syntax "u " num : term
#check 1
