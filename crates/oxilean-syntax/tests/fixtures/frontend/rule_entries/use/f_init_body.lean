import Lean
open Lean

initialize zzzInitRef : IO.Ref Nat ← IO.mkRef 0
initialize do
  pure ()
syntax "zzz_after_init" : term
#check_failure zzz_after_init
