-- W11 S4q (finding C2 of the check of S4o and S4p; its probe LitUserParam, the positive control moved to the end): premise P0 of the harmless-instance argument names the definition's parameters of any type. A literal at a parameter of a USER type of a user parser function: without an instance Lean fails `fW 5` (OfNat W 5) and `fW "abc"` (type mismatch) and still registers the same parser through error recovery (the definition with `sorry`); with the narrowed `instance : Zero W` the numeral `0` elaborates through the toolchain instance `Zero.toOfNat0`; every syntax registers and parses; the port does not evaluate the anonymous constructor of the control (the gap there, the wide side)
import Lean
open Lean Parser
structure W where n : Nat
def fW (w : W) : Parser := ident
-- input 1: a numeral at the W-typed parameter (no OfNat W 5 instance anywhere)
def qW : Parser := fW 5
syntax "zzqw" qW : term
#check (zzqw foo)
-- input 2: a string literal at the W-typed parameter
def qWs : Parser := fW "abc"
syntax "zzqws" qWs : term
#check (zzqws foo)
-- input 3: a narrowed toolchain class instance at W (Zero: one parameter, narrowed by S4p) makes
-- `OfNat W 0` succeed through the toolchain instance Zero.toOfNat0 (priority 300)
instance : Zero W := ⟨⟨7⟩⟩
def qW0 : Parser := fW 0
syntax "zzqw0" qW0 : term
#check (zzqw0 foo)
-- the positive control of the probe: an argument of type W; the syntax registers and parses
def qW2 : Parser := fW ⟨5⟩
syntax "zzqw2" qW2 : term
#check (zzqw2 foo)
