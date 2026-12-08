theorem t1 (n : Nat) : n + 0 = n := rfl
theorem t2 (n : Nat) : 0 + n = n := Nat.zero_add n

attribute [simp] t1

attribute [local simp] t1 t2

@[simp] theorem s1 (n : Nat) : n * 1 = n := Nat.mul_one n

attribute [-simp] s1

def myId (n : Nat) : Nat := n

attribute [reducible] myId

theorem my_id_eq (n : Nat) : myId n = n := by
  rfl

namespace Q

theorem q_add (n : Nat) : n + 0 = n := rfl

attribute [simp] q_add

end Q

attribute [simp] Q.q_add

attribute [simp] notThere

attribute [simp]
  t2

theorem known (p : Prop) (hp : p) : p := by
  exact hp
