import Lean
open Lean Parser
namespace N
scoped syntax (name := X.c1) "zza1" : term
scoped macro (name := X.c2) "zza2" : term => `(1)
scoped notation (name := X.c3) "zza3" => 1
scoped infixl:65 (name := X.c4) " zza4 " => Nat.add
@[scoped term_parser] def X.c6 : Parser := leading_parser "zza6"
scoped syntax (name := c7) "zza7" : term
scoped notation "zza8" => 1
scoped syntax (name := X.Y.c9) "zza9" : term
example (zza1 : Nat) : Nat := zza1
example (zza2 : Nat) : Nat := zza2
example (zza3 : Nat) : Nat := zza3
example (zza4 : Nat) : Nat := zza4
example (zza6 : Nat) : Nat := zza6
example (zza7 : Nat) : Nat := 0
example (zza8 : Nat) : Nat := 0
example (zza9 : Nat) : Nat := zza9
section
open X
example (zza1 : Nat) : Nat := 0
example (zza2 : Nat) : Nat := 0
example (zza3 : Nat) : Nat := 0
example (zza4 : Nat) : Nat := 0
example (zza6 : Nat) : Nat := 0
example (zza9 : Nat) : Nat := zza9
end
end N
example (zza7 : Nat) : Nat := zza7
open N.X.Y
example (zza1 : Nat) : Nat := zza1
example (zza9 : Nat) : Nat := 0
