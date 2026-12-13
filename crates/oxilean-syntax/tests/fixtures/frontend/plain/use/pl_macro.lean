-- W11 S4n (the plain elaboration context): channel N in a macro right side: a section variable named like a closed-set function (finding C2; probe SvMacro.lean)
import Lean
open Lean

-- A `macro` whose right side's antiquotation term names `mkIdent`: under a section variable of
-- that name, Lean resolves the local (the generated macro definition takes it as a binder).
section M
variable (mkIdent : Name → Ident)
macro "mkcatV" : command => `(declare_syntax_cat $(mkIdent `catV))
end M
mkcatV
syntax "tokV" : catV
#check 1

-- control: the same macro without the variable
macro "mkcatG" : command => `(declare_syntax_cat $(mkIdent `catG))
mkcatG
syntax "tokG" : catG
#check 2
