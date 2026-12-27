import Lean
mutual
instance zzi : Inhabited Nat := ⟨0⟩
@[term_parser] def zzk9 : Lean.Parser.Parser := leading_parser "zzt9"
end
example (zzt9 : Nat) : Nat := zzt9
