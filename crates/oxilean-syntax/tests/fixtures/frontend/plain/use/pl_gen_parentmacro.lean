-- Eighth run: a macro of the file on applications rewrites the parent.
structure P (n : Nat) where
  a : Nat
structure Q (n : Nat) where
  Glob : Nat
structure S0 extends P 1 where
  s : Nat
syntax (name := S0.Glob) "zzS0" : term
macro_rules
  | `(P $x) => `(Q $x)
structure S extends P 1 where
  s : Nat
#guard_msgs (drop error) in
syntax (name := S.Glob) "zzS1" : term
example (zzS1 : Nat) : Nat := zzS1
