-- W11 S4v, seventh run (found in its review): the `protected` flag of a constant read from
-- text is no fact of Lean's. Two imported modules declare `XP.Char`; Lean refused PlGenE's,
-- which says `protected`, and holds PlGenF's, which does not. Inside `namespace XP` the
-- atomic `Char` is therefore `XP.Char` in Lean, while the port passes over it as protected
-- and finds the toolchain's root `Char`. Controls: `R0.Other` (outside the namespace the root
-- `Char` is the only candidate: the record is made) and `XP.R.Other` register.
import PlGenE
import PlGenF
structure R0 extends Char where
  y0 : Nat
syntax (name := R0.Other) "zzC0" : term
#check (zzC0)
namespace XP
structure R extends Char where
  y : Nat
end XP
syntax (name := XP.R.Glob) "zzA1" : term
#check (zzA1)
syntax (name := XP.R.Other) "zzC1" : term
#check (zzC1)
#check @XP.R.toChar
