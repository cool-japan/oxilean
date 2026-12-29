import Lean
section
open Lean Parser
protected initialize Qrp13.zzrp13 : IO.Ref Nat ← IO.mkRef 0
syntax (name := Qrp13.zzrp13) "zzkrp13" : term
end
example (zzkrp13 : Nat) : Nat := zzkrp13
