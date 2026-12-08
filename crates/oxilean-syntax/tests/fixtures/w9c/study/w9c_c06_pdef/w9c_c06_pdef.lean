import Lean
open Lean Parser
def pd1 : Parser := leading_parser "pd1!" >> numLit
def pd2 : Parser := "pd2!" >> many1 ident
def pd3 := leading_parser "pd3!" >> optional numLit
syntax "use1 " pd1 : term
def u1 := use1 pd1! 3
syntax "use2 " pd2 : term
def u2 := use2 pd2! a b
syntax "use3 " pd3 : term
def u3 := use3 pd3!
def pd4 : TrailingParser := trailing_parser " pd4! " >> termParser 51
def pd5 : Parser := node `w9.pd5 ("pd5!" >> sepBy1 numLit ",")
syntax "use5 " pd5 : term
def u5 := use5 pd5! 1, 2
@[term_parser] def pd6 := leading_parser "pd6!" >> numLit
def u6 := pd6! 1
@[term_parser low] def pd7 := leading_parser "pd7!" >> numLit
def u7 := pd7! 2
@[command_parser] def pd8 := leading_parser "#pd8"
#pd8
def pd9 : Parser := withAntiquot (mkAntiquot "pd9" `w9.pd9) (node `w9.pd9 ("pd9!" >> ident))
syntax "use9 " pd9 : term
def u9 := use9 pd9! z
def pd10 : ParserDescr := ParserDescr.node `w9.pd10 1024 (ParserDescr.symbol "pd10!")
syntax "use10 " pd10 : term
def u10 := use10 pd10!
def pd11 : Parser := leading_parser:max "pd11!" >> termParser maxPrec
syntax "use11 " pd11 : term
def u11 := use11 pd11! 1
def pd12 := atomic ("pd12" >> "!") >> numLit
syntax "use12 " pd12 : term
def u12 := use12 pd12! 1
@[tactic_parser] def pd13 := leading_parser "pd13tac"
example : True := by pd13tac
def pd14 (s : String) : Parser := symbol s >> numLit
def pd15 : Parser := pd14 "pd15!"
syntax "use15 " pd15 : term
def u15 := use15 pd15! 4
@[term_parser] def pd16 := trailing_parser:65:0 " pd16! " >> termParser 66
def u16 := 1 pd16! 2
def pd17 : Parser := ppSpace >> "pd17!" >> ppLine >> numLit
syntax "use17 " pd17 : term
def u17 := use17 pd17! 1
