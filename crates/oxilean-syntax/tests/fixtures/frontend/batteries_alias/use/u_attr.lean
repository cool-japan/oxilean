import AliasT.Decl
syntax myAP := "myap!"
@[term_parser] alias myAQ := myAP
#check myap!
