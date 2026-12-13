-- only @[simp] and instance (expected: known, Lean's trees)
def f (n : Nat) : Nat := n
@[simp] theorem f_id (n : Nat) : f n = n := rfl
structure S where v : Nat
instance : Inhabited S := ⟨⟨0⟩⟩
example : f 2 = 2 := by simp
syntax "u " num : term
#check 1
