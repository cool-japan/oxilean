import Lean
open Lean Parser
class ZzC (α : Type) where
  zzv : Nat
macro "zzmk" : command => `(instance : ZzC Nat := ⟨zzgo 0⟩
  where zzgo (n : Nat) : Nat := n
  @[term_parser] def instZzCNat.zzgo : Lean.Parser.Parser := leading_parser "zzu1")
zzmk
example (zzu1 : Nat) : Nat := zzu1
