macro "w11f " n:ident s:str : command => `(def $(Lean.mkIdent (`W11F ++ n.getId)) : String := $(Lean.quote ("a" ++ "b")) ++ $s)
w11f termW11f "c"
namespace W11F
syntax "w11f" : term
end W11F
#check w11f
