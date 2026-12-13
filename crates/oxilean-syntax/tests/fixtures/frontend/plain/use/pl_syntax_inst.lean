-- W11 S4n (the plain elaboration context): channel I for a generating command: under `variable [OfNat Nat 1024]` every `syntax` fails in Lean (finding C8; probe SvSyntaxInst.lean)
import Lean
open Lean Parser

section O
variable [OfNat Nat 1024]
-- positive control: does a literal 1024 capture the local instance?
def nUse : Nat := 1024
#check nUse
-- the generated ParserDescr of `syntax` carries the precedence literal (max = 1024)
syntax "fooO" : term
syntax:1024 "fooP " ident : term
end O
#check fooO
#check fooP abc

-- plain control outside any section
syntax "fooC" : term
#check fooC
