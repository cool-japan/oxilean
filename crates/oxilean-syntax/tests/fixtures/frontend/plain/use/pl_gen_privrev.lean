-- W11 S4v, third run, third instance (`checkNotAlreadyDeclared`,
-- `Lean/Elab/DeclModifiers.lean:50-55`, the other direction): the private name of a `local
-- syntax (name := pubc)` is refused when the public constant `pubc` exists ("a non-private
-- declaration `pubc` has already been declared"); a free name registers.
def pubc : Nat := 0
local syntax (name := pubcFree) "tokYa" : term
#check (tokYa)
local syntax (name := pubc) "tokYb" : term
#check (tokYb)
