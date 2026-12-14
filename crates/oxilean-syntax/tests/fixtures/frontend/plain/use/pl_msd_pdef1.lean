import Lean
-- S4s D1: a parser function whose instance-implicit argument needs three nested pending instance problems (T 0: fails at maxSynthPendingDepth 1, found at 3), used in an attributed parser definition and a syntax
class S (n : Nat) where val : Nat
instance : S 0 := ⟨0⟩
class R (n : Nat) where val : Nat
instance [k : S 0] : R (@OfNat.ofNat Nat 0 ⟨k.val⟩) := ⟨0⟩
class P (n : Nat) where val : Nat
instance [j : R 0] : P (@OfNat.ofNat Nat 0 ⟨j.val⟩) := ⟨0⟩
class T (n : Nat) where val : Nat
instance [i : P 0] : T (@OfNat.ofNat Nat 0 ⟨i.val⟩) := ⟨7⟩
set_option maxSynthPendingDepth 1
open Lean Parser
def fT [T 0] : Parser := symbol "zzft"
@[term_parser] def pT : Parser := leading_parser "zzpt " >> fT
#check zzpt zzft
syntax "zzst " fT : term
#check zzst zzft
