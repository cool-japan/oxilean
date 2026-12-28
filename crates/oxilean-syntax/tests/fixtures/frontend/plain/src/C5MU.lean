import Lean
open Lean Elab Parser
section
@[local term_parser] def zzp : Parser := leadingNode `zzk maxPrec ("zzt " >> termParser)
macro "zzmk" : term => `(zzt 5)
end
syntax (name := zzW) "zzw " command : term
macro "zzmkb" : term => `(zzw #synth Nat)
