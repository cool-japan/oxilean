import Lean
-- S4s D1: notation and syntax right sides with a term that needs three nested pending instance problems (T 0): the registration is the syntax; only the elaboration at the use differs
class S (n : Nat) where val : Nat
instance : S 0 := ⟨0⟩
class R (n : Nat) where val : Nat
instance [k : S 0] : R (@OfNat.ofNat Nat 0 ⟨k.val⟩) := ⟨0⟩
class P (n : Nat) where val : Nat
instance [j : R 0] : P (@OfNat.ofNat Nat 0 ⟨j.val⟩) := ⟨0⟩
class T (n : Nat) where val : Nat
instance [i : P 0] : T (@OfNat.ofNat Nat 0 ⟨i.val⟩) := ⟨7⟩
set_option maxSynthPendingDepth 3
notation "zznt" => (T.val 0 : Nat)
#check zznt
syntax "zzsy" : term
macro_rules | `(zzsy) => `((T.val 0 : Nat))
#check zzsy
