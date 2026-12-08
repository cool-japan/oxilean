theorem s1 (P Q : Nat → Prop) (h : ∀ n, P n) (hq : Q 0) (hq1 : Q 1) : P 2 ∧ Q 0 := by
  specialize h 2
  exact ⟨h, hq⟩

theorem s2 (R : Nat → Nat → Prop) (h : ∀ a b, R a b) (k : Nat) (hk : k = k) : R k k := by
  specialize h k k
  exact h

theorem s3 (p q r : Prop) (hp : p) (h : p → q) (hr : r) (hqr : q → r → p) : q := by
  specialize h hp
  exact h

theorem s4 (P : Nat → Prop) (h : ∀ n, P n) (a : Nat) : P a := by
  have h1 := h 1
  have h2 := h 2
  specialize h a
  exact h

theorem a1 (p q r : Prop) (hq : q) (h : p → q → r) : q := by
  apply h

theorem a2 (p q r : Prop) (hr : r) (h : p → q) : r := by
  apply h

theorem a3 (P : Nat → Prop) (h : ∀ n, P n → P (Nat.succ n)) (a : Nat) : P a := by
  apply h

inductive Tone where
  | hi
  | lo

def Tone.swap : Tone → Tone
  | .hi => .lo
  | .lo => .hi

theorem tone_refl (t : Tone) : t = t := rfl

def toneId (t : Tone) : Tone := t

theorem swap_hi : Tone.swap Tone.hi = Tone.lo := rfl

def c1 : Nat := Nat.zero

#check c1

#check @c1

#check (fun (p : Prop) (hp : p) => hp)

#eval c1

#print c1

#print axioms c1

#reduce c1
