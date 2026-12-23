-- Eighth run: a parent `h.Foo` where `h` is a binder of the header is `X.Foo h`, not the global
-- constant `h.Foo`.
structure X where
  x : Nat
structure X.Foo (h : X) where
  Glob : Nat
structure h.Foo where
  a : Nat
structure S0 (k : X) extends h.Foo where
  s : Nat
syntax (name := S0.Glob) "zzS0" : term
structure S (h : X) extends h.Foo where
  s : Nat
#guard_msgs (drop error) in
syntax (name := S.Glob) "zzS1" : term
example (zzS1 : Nat) : Nat := zzS1
