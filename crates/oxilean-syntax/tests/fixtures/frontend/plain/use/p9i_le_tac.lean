import P9LeTac
open Lean Parser
def zzp : Parser := ident >> ident
syntax "zzfoo " zzp : term
example (zzfoo : Nat) : Nat := zzfoo
