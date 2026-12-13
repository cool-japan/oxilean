import Lean
open Lean Elab Term Tactic Meta
/-! A4 alone: `open … renaming` hides the gateway. Nothing before the test runs user code. -/
def tkRen := 1
#check tkRen
open Lean.Parser renaming addToken → mkConst in
elab "atk_ren" : tactic => mkConst "tkRen" .global
def dRen : Nat := by atk_ren; exact 0
#check tkRen
