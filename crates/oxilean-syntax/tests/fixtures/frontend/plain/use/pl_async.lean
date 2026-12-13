-- W11 S4n instance 4: `set_option Elab.async false` (on the allow-list: it moves kernel checks, compilation and theorem bodies between tasks, not what is elaborated or registered); probes7/Async_{true,false,none}.lean agree
import Lean
open Lean Parser
set_option Elab.async false
def pA : Parser := ident >> "zz" >> ident
syntax "fooA " pA : term
@[term_parser] def fooP : Parser := leading_parser "fooP " >> ident
declare_syntax_cat mycat
syntax "mk" : mycat
macro "fooM " x:ident : term => `($x + 1)
#check fooA x zz y
#check fooP q
#check fun (y : Nat) => fooM y
#check (2 : Nat)
