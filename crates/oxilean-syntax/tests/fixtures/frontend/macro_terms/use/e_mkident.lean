macro "w11mk " n:ident s:str : command => `(syntax (name := $(mkIdent $ `W11Pre ++ n.getId)) $s:str : term)
w11mk foo "w11foo"
#check w11foo
