-- W11 S4r: a numeral at a `String` position of a toolchain combinator, directly (`symbol 5`). Positive control first (`symbol "zzna"`: known). Lean fails the definition (no `OfNat String 5`) and the syntax naming it registers nothing; the port: the gap at `def qn`
import Lean
open Lean Parser
def qa : Parser := symbol "zzna" >> ident
syntax "zznb" qa : term
#check (zznb zzna foo)
def qn : Parser := symbol 5 >> ident
syntax "zznc" qn : term
#check (zznc 5 foo)
#check (zznc foo)
