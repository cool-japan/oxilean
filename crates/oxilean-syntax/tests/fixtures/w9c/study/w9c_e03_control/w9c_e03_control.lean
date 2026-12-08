def c01 (b : Bool) : Nat := if b then 1 else 0
def c02 (n : Nat) : Nat := if h : n = 0 then 0 else n - 1
def c03 (o : Option Nat) : Nat := if let some x := o then x else 0
def c04 (n : Nat) : Nat := if n < 3 then 0 else if n < 5 then 1 else 2
def c05 : Nat := let x := 1; x + 1
def c06 : Nat :=
  let x := 1
  let y : Nat := 2
  x + y
def c07 : Nat := let (a, b) := (1, 2); a + b
def c08 : Nat := let ⟨a, b⟩ := (1, 2); a + b
def c09 : Nat := let rec go : Nat → Nat | 0 => 0 | n + 1 => go n; go 3
def c10 : 1 = 1 := have h : 1 = 1 := rfl; h
def c11 : 1 = 1 := have : 1 = 1 := rfl
  this
def c12 : 1 = 1 := show 1 = 1 from rfl
def c13 : 1 = 1 := show 1 = 1 by rfl
def c14 : 2 = 2 := suffices h : 1 = 1 from rfl
  rfl
theorem c15 (a b c : Nat) (h1 : a = b) (h2 : b = c) : a = c :=
  calc a = b := h1
    _ = c := h2
theorem c16 (a b : Nat) (h : a = b) : a = b := calc
  a = b := h
theorem c17 (a b c : Nat) (h1 : a ≤ b) (h2 : b < c) : a < c :=
  calc a ≤ b := h1
       _ < c := h2
def c18 : Nat := let_fun x := 1; x
def c19 : Nat := let x := 1
  x
def c20 (n : Nat) := if n = 0 ∧ True then 1 else 2
def c21 (o : Option Nat) := if let .some x := o then x else 0
def c22 := have := 3; this
def c23 : True := have h₁ : True := trivial; have h₂ : True := h₁; h₂
def c24 : Nat := let f (x : Nat) := x + 1; f 2
def c25 : Nat := let f : Nat → Nat := fun x => x; f 1
def c26 : Nat := have f (x : Nat) : x = x := rfl; 0
example : 1 = 1 := by
  calc 1 = 1 := rfl
