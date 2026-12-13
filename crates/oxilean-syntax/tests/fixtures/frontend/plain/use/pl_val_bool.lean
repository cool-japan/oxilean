-- W11 S4r: a parameter of a TOOLCHAIN type that differs from the position's (`(b : Bool)` passed to `checkPrec`, whose parameter is a `Nat`). Positive control first (a `Nat` parameter: known). The port does not model a coercion from `Bool` to `Nat`: the gap at `def hb`, whatever Lean does
import Lean
open Lean Parser
def fN (n : Nat) : Parser := checkPrec n >> ident
def qN : Parser := fN 5
syntax "zzbn" qN : term
#check (zzbn foo)
def hb (b : Bool) : Parser := checkPrec b >> ident
def qb : Parser := hb true
syntax "zzbb" qb : term
#check (zzbb foo)
#check (zzbb)
