import Lean
open Lean Elab Term Tactic Meta
/-! A3 alone: `#check` (withoutModifyingEnv) with a user term elaborator writing channel P. -/
elab "atk_p " s:str : term => do
  Lean.Parser.parserAliasesRef.modify (·.insert (Name.mkSimple s.getString) (.const Lean.Parser.ident))
  return mkConst ``Nat.zero
syntax "atkm1 " num : term
#check atkm1 xyz
#check atk_p "num"
syntax "atkm2 " num : term
#check atkm2 xyz
