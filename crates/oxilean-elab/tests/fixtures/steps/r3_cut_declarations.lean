theorem r1 (a b : Nat) (h : a = b) : b = a := by
  exact h ▸ rfl

theorem r2 (a b : Nat) (h : a = b) : b = a := h ▸ rfl

def r3 (f : Nat → Nat) (x : Nat) : Nat := f $ x

def r4 (x : Nat) : Nat := x |>.succ

def r5 : Nat := aux 1
where
  aux (n : Nat) : Nat := n

def r6 (n : Nat) : Nat := n
termination_by n

theorem r7 (p : Prop) (hp : p) : p := by
  exact id <| hp

theorem r8 (p : Prop) (hp : p) : p := by
  exact hp

theorem r9 (a b : Nat) (h : a = b) : b = a := h ¤ rfl

theorem r10 (p : Prop) (hp : p) : p := hp
