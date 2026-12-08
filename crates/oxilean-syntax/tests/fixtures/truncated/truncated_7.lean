@[simp] theorem s1 : 1 + 0 = 1 := rfl
@[simp ←] theorem s2 : 1 = 1 + 0 := rfl
@[simp↓] theorem s3 : 0 + 1 = 1 := rfl
@[local simp] theorem s4 : 2 + 0 = 2 := rfl
@[scoped simp] theorem s5 : 3 + 0 = 3 := rfl
@[instance 100] def i1 : Inhabited Nat := ⟨0⟩
@[macro_inline] def mi (b : Bool) := b
@[specialize] def sp (f : Nat → Nat) := f 1
@[export w9c_exported] def ex1 := 1
@[extern "w9c_c_fn"] opaque ext : Nat → Nat
@[inline, reducible] def ir := 1
@[simp, grind =] theorem s6 : 4 + 0 = 4 := rfl
@[implemented_by mi] def mi2 (b : Bool) := b
@[deprecated "use ir" (since := "2026-01-01")] def dep := 1
@[match_pattern] def mp := Nat.succ
attribute [simp] s1 s2
attribute [local instance] i1
attribute [-instance] i1
attribute [scoped simp] s1 in
theorem s7 : True := trivial
/-- doc for s8 -/
@[simp]
theorem s8 : 5 + 0 = 5 := rfl
/-- doc for structure -/
structure St where
  /-- field doc -/
  x : Nat
  /-- another -/
  y : Nat := 0
/-