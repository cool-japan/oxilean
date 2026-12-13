import Lean
/-! attack-b probe: commands that decisions.rs counts as `NoEffect` but that elaborate user
terms: `#guard` (liftTermElabM, no withoutModifyingEnv, then evalExpr) and `#check`
(withoutModifyingEnv: channel P only). -/
open Lean Elab Term Parser

elab "abG" : term => do
  addToken "abtkGuard" .global
  return mkConst ``true

elab "abC" : term => do
  parserAliasesRef.modify (·.insert `num (.const ident))
  return mkConst ``Nat.zero

-- channel E through #guard: if the token is added, the next def fails to parse
#guard abG
def abtkGuard : Nat := 1

-- channel P through #check (inside withoutModifyingEnv)
syntax "abn0 " num : term
macro_rules | `(abn0 $_x) => `(0)
#check (abn0 foo0)
#check abC
syntax "abn1 " num : term
macro_rules | `(abn1 $_x) => `(0)
#check (abn1 foo1)
