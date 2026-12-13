import Ih7.A
/-! check7 two-module probe, module B: inherit_doc of a docstring from the imported module A.
Case U (alias num): source srcU, renderer NOT registered: expected no fire.
Case R (alias str): source srcR, renderer registered in A (an R registration in force): fires iff
inherit_doc renders through it. Controls before each attribute; checks after. -/
open Lean

syntax "cU " num : term
#check cU abc
syntax "cR " str : term
#check cR abc

/-- the inheriting target, case U -/
def tgtU := 1
attribute [inherit_doc srcU] tgtU
syntax "qU " num : term
#check qU abc

def tgtR := 1
attribute [inherit_doc srcR] tgtR
syntax "qR " str : term
#check qR abc

-- positive control of the detector in B (alias num, which case U left untouched; p7a's hexnum
-- control was void: `abc` is a hex numeral)
#eval hij `num 0
syntax "p6 " num : term
#check p6 abc
