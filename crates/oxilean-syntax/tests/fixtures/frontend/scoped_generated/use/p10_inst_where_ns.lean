import Lean
open Lean Parser
class ZzC (α : Type) where
  zzv : Nat
macro "zzmk" : command => `(instance : ZzC Nat := ⟨zzgo 0⟩
  where zzgo (n : Nat) : Nat := n
  @[term_parser] def instZzCNat.zzgo : Lean.Parser.Parser := leading_parser "zzu2")
namespace ZzN
zzmk
end ZzN
example (zzu2 : Nat) : Nat := zzu2
