-- The namespace of the constant made by the macro: `open f.Go` succeeds.
macro "recm! " x:ident : term => `(let rec $x:ident : Nat → Nat := fun n => n; $x 1)
def f : Nat := recm! Go.x
def g : Nat := 1
syntax (name := g.Go) "zzC" : term
macro_rules | `(zzC) => `(3)
example : Nat := zzC
section
open f.Go
end
