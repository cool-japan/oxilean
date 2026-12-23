-- W11 S4v (second run, point 3): an `instance` and a `@[simp]` theorem Lean refuses because the
-- name exists (the attribute of the refused one never runs; `repr` keeps the first instance's
-- "a"); free names below them register (uppercase: off rule (a)'s generator suffixes).
structure T where
  x : Nat
def f : Nat := 1
instance instReprT : Repr T := ⟨fun _ _ => "a"⟩
instance instReprT : Repr T := ⟨fun _ _ => "b"⟩
@[simp] theorem th : f = 1 := rfl
@[simp] theorem th : f = f := rfl
syntax (name := th.Zz) "zzth" : term
syntax (name := instReprT.Zz) "zzinst" : term
#check (zzth)
#check (zzinst)
