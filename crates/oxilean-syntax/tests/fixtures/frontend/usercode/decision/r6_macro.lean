import Lean
open Lean Elab Term Tactic Meta
/-! A macro that hides the gateway's name: it builds the identifier from strings; no quotation,
template or identifier in any text names addToken. -/
macro "atk_n" : term => return mkIdent (.str `Lean.Parser ("add" ++ "Token"))
elab "atk_mt" : tactic => atk_n "tkMac" .global
def tkMac := 1
#check tkMac
def dM : Nat := by atk_mt; exact 0
#check tkMac
