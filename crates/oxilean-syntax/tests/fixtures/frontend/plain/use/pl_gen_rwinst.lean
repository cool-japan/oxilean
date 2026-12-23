-- The `let rec` of a macro in an instance without a name lies below the generated name.
class Cl (α : Type) where
  a : Nat
syntax (name := goFree) "zzC" : term
macro_rules | `(zzC) => `(3)
example : Nat := zzC
macro "recm! " x:ident : term => `(let rec $x:ident : Nat → Nat := fun n => n; $x 1)
instance : Cl Nat where
  a := recm! go
instance : Cl Bool := ⟨recm! go⟩
#guard_msgs (drop error) in
syntax (name := instClBool.go) "zz1" : term
example (zz1 : Nat) : Nat := zz1
#check @instClBool.go
