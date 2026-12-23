-- The second consumer: a later declaration in the file itself. Lean refuses `structure S.Glob`
-- (an inherited field), so `S.Glob` is no namespace and `open S.Glob` fails.
structure Foo (α : Type) where
  foo0 : α
structure Bar where
  Glob : Nat
structure C0 extends Foo Nat where
  y : Nat
macro_rules | `(Foo $_a) => `(Bar)
structure C0.Glob where
  a : Nat
structure S extends Foo Nat where
  y : Nat
#guard_msgs (drop error) in
structure S.Glob where
  a : Nat
#guard_msgs (drop error) in
#check @S.Glob
#guard_msgs (drop error) in
open S.Glob
