-- Eighth run: the fields of an earlier parent are locals when Lean elaborates the next parent.
structure X where
  x : Nat
structure X.Foo (h : X) where
  Glob : Nat
structure h.Foo where
  a : Nat
structure A where
  h : X
structure S0 extends h.Foo, A where
  s : Nat
syntax (name := S0.Glob) "zzS0" : term
structure S extends A, h.Foo where
  s : Nat
#guard_msgs (drop error) in
syntax (name := S.Glob) "zzS1" : term
example (zzS1 : Nat) : Nat := zzS1
