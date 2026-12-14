import Lean
-- S4s D1: a command macro whose antiquotation term needs three nested pending instance problems (T 0: fails at maxSynthPendingDepth 1, found at 3); its use registers a syntax only where the macro elaborated
class S (n : Nat) where val : Nat
instance : S 0 := ⟨0⟩
class R (n : Nat) where val : Nat
instance [k : S 0] : R (@OfNat.ofNat Nat 0 ⟨k.val⟩) := ⟨0⟩
class P (n : Nat) where val : Nat
instance [j : R 0] : P (@OfNat.ofNat Nat 0 ⟨j.val⟩) := ⟨0⟩
class T (n : Nat) where val : Nat
instance [i : P 0] : T (@OfNat.ofNat Nat 0 ⟨i.val⟩) := ⟨7⟩
set_option maxSynthPendingDepth 1
open Lean
macro "zzmk" : command => `(syntax $(Lean.Syntax.mkStrLit ("zzm" ++ toString (T.val 0))):str : term)
zzmk
#check zzm7
