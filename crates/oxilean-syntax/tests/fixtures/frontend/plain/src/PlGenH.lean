-- Step S4v, eighth run, findings A-M1 and A-M2 of its check: declarations whose text a macro
-- rule rewrites. The importers cannot see the local rules.
macro "recm! " x:ident : term => `(let rec $x:ident : Nat → Nat := fun n => n; $x 1)
def f : Nat := recm! go
def F : Nat := recm! Go
def g0 : Nat := 1
theorem G0 : True := trivial
structure Foo (α : Type) where
  foo0 : α
structure Bar where
  Glob : Nat
structure C0 extends Foo Nat where
  y : Nat
local macro_rules | `(Foo $_a) => `(Bar)
structure S extends Foo Nat where
  y : Nat
