-- W11 S4r, instance 2 (probe w11-s4r-work/probe2/ElabErrAttr.lean): a definition with an elaboration error the port CAN show (an unknown identifier) is still added by Lean, with `sorry`; at an unused parameter (`fW foo`, `fW (w : W) : Parser := ident`) the compiler drops the `sorry` and every decision that evaluates the definition registers: a parser attribute on it (`qA`), a `syntax` naming it (`qU`), a later attributed definition using it (`qB`), an `attribute` command (`qD`); at a used position (`>> foo`) nothing registers (`qC`). The port cannot run Lean's compiler: the gap from the first parser definition with an error on. Positive control first: an attributed parser definition without an error registers and stays known (the port evaluates no anonymous constructor at `W`, so the control does not call `fW`)
import Lean
open Lean Parser
structure W where n : Nat
def fW (w : W) : Parser := ident
@[term_parser] def qOk : Parser := leading_parser "zzok " >> ident
#check (zzok x)
@[term_parser] def qA : Parser := leading_parser "zzqa " >> fW foo
#check (zzqa x)
def qU : Parser := fW foo
syntax "zzqu" qU : term
#check (zzqu x)
@[term_parser] def qB : Parser := leading_parser "zzqb " >> qU
#check (zzqb x)
@[term_parser] def qC : Parser := leading_parser "zzqc " >> foo
#check (zzqc x)
def qD : Parser := leading_parser "zzqd " >> fW foo
attribute [term_parser] qD
#check (zzqd x)
