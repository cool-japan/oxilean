namespace A
variable (n : Nat)

theorem a1 : n = n := rfl

theorem a2 : n = n := by
  cases n with
  | zero => rfl
  | succ m => rfl

def g : Nat → Nat := fun k => match k with | 0 => 1 | _ => 0

theorem a3 : n = n := a1 n

section
variable (m : Nat)
theorem a4 : m = m := rfl
end

theorem a5 : n = n := rfl
end A

theorem a6 : A.a5 Nat.zero = rfl := rfl
