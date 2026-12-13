import Atk.B
/-! Importer. No `open` of AtkS yet. -/
-- B1 at import: alias `char`
syntax "atkc2 " char : term
#check atkc2 xyz
-- B2 at import: alias `str`
syntax "atks2 " str : term
#check atks2 xyz
-- B3: builtin_initialize token
def atkBI := 1
-- B4: alias `name` before and after `open AtkS`
syntax "atkn1 " name : term
#check atkn1 xyz
open AtkS
syntax "atkn2 " name : term
#check atkn2 xyz
-- A3 redone (s1_local used `hexnum`, which accepts `abc`): `#check` with a term elaborator
-- writing the alias `num`.
elab "atk_p " s:str : term => do
  Lean.Parser.parserAliasesRef.modify (·.insert (Lean.Name.mkSimple s.getString) (.const Lean.Parser.ident))
  return Lean.mkConst ``Nat.zero
syntax "atkm1 " num : term
#check atkm1 xyz
#check atk_p "num"
syntax "atkm2 " num : term
#check atkm2 xyz
