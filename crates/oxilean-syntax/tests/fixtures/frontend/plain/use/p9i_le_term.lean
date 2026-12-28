import P9LeT
open Lean Parser
def zzp : Parser := ident >> ident
syntax "zzfoo " zzp : term
example (zzfoo : Nat) : Nat := zzfoo
