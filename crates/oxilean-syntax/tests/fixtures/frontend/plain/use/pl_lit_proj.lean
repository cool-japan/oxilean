-- W11 S4q (finding C2), beside `pl_lit_user`: a value of a user type reaches toolchain data through a PROJECTION, not a coercion: `checkPrec w.n` in a user parser function with a parameter `w : W`; with the narrowed `instance : Zero W := ⟨⟨7⟩⟩` Lean elaborates `fP 0` to `fP ⟨7⟩`, so the parser checks precedence 7; Lean registers every syntax and parses `zzqp foo` at precedence 0; the port does not evaluate a projection of a parameter (no reading of the user type's value): the gap at the definition, the wide side
import Lean
open Lean Parser
structure W where n : Nat
def fP (w : W) : Parser := checkPrec w.n >> ident
def qP1 : Parser := fP ⟨5⟩
syntax "zzqp1" qP1 : term
#check (zzqp1 foo)
instance : Zero W := ⟨⟨7⟩⟩
def qP : Parser := fP 0
syntax "zzqp" qP : term
#check (zzqp foo)
