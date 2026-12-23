-- Eighth run: the same with a variable of the section.
structure X where
  x : Nat
structure X.Foo (h : X) where
  Glob : Nat
structure h.Foo where
  a : Nat
section
variable (h : X)
end
structure S0 extends h.Foo where
  s : Nat
syntax (name := S0.Glob) "zzS0" : term
section
variable (h : X)
structure S extends h.Foo where
  s : Nat
end
#guard_msgs (drop error) in
syntax (name := S.Glob) "zzS1" : term
example (zzS1 : Nat) : Nat := zzS1
