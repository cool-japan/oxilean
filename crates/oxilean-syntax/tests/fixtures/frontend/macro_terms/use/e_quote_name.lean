open Lean in
macro "w11q " n:ident : command => `(def $(mkIdent n.getId) : Lean.Name := $(quote n.getId))
w11q w11qa
namespace w11qa
end w11qa
syntax "w11after" : term
#check w11after
