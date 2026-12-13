import Uc.M
/-! T2 probe: an imported attribute's `add` at `@[uc_tk]`, and an imported deriving handler. -/
open Lean Elab Command Parser
def uctkAttr := 1
def uctkDeriv := 1
#check uctkAttr
@[uc_tk] def f := 1
-- does the next command parse differently (uctkAttr now a token)?
#check uctkAttr
#check uctkDeriv
structure S where
  x : Nat
deriving Uc.UcClass
#check uctkDeriv
