-- The same with the binder in a `variable` command.
macro "mkv! " : term => `(Fin $(Lean.mkIdent `h))
structure Nat.Foo (n : Nat) where
  a : Nat
structure h.Foo where
  b : Nat
structure C extends h.Foo where
  c : Nat
syntax (name := C.a) "zzC" : term
macro_rules | `(zzC) => `(3)
example : Nat := zzC
section
variable (x : mkv!)
structure R extends h.Foo where
  c : Nat
end
#guard_msgs (drop error) in
syntax (name := R.a) "zz1" : term
example (zz1 : Nat) : Nat := zz1
#check @R.toFoo
