import Lean
class ZzC (α : Type) where
  zzc : α
macro "zzmk" : command => `(instance : ZzC Nat := ⟨0⟩)
zzmk
@[term_parser] def instZzCNat : Lean.Parser.Parser := leading_parser "zzi1"
example (zzi1 : Nat) : Nat := zzi1
