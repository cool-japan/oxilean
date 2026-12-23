-- W11 S4v, seventh run (found in its review): two imported modules read from their text both
-- declare `XC`; Lean holds the coinductive predicate of PlGenD (PlGenC's structure was
-- refused under `#guard_msgs`), so what one summary says about `XC` (a structure without
-- parents) is not what Lean holds: no list per kind answers below it. Control: the uppercase
-- `XC.Other` registers.
import PlGenC
import PlGenD
syntax (name := XC.Other) "zzC0" : term
#check (zzC0)
syntax (name := XC.functor_unfold) "zzA1" : term
#check (zzA1)
#check @XC.functor_unfold
#check @XC.step
