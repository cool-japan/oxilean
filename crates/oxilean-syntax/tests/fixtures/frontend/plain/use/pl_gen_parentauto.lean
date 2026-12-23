-- A macro in a binder of the header makes up the auto-bound name `h`: the parent is `Nat.Foo h`.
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
structure R (x : mkv!) extends h.Foo where
  c : Nat
#guard_msgs (drop error) in
syntax (name := R.a) "zz1" : term
example (zz1 : Nat) : Nat := zz1
#check @R.toFoo
