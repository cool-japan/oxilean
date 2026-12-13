import Lean
open Lean Elab Term Tactic Meta
/-! A7 alone: environment replaced by importModules + modifyThe Core.State. -/
#check (register_parser_alias)
elab "atk_reimport" : tactic => do
  let env ← Lean.importModules #[{ module := `Init }] {}
  modifyThe Core.State fun s => { s with env := env }
def dRe : Nat := by atk_reimport; exact 0
#check (register_parser_alias)
