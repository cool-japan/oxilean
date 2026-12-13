-- W11 S4r (the route S4q measured, its probe ParamUserType): a parameter of a USER type passed on to a toolchain data position (`checkPrec w`, `w : W`, the position's type `Nat`). Positive control first: a `Nat` parameter at `checkPrec` stays known and registers. Then Lean fails `h` (Application type mismatch), adds it with `sorry`, and the syntax naming `q := h 5` registers nothing ("cannot evaluate code because 'h._redArg' uses 'sorry'"); the port cannot show the argument is accepted at the position: the gap at `def h`
import Lean
open Lean Parser
def fN (n : Nat) : Parser := checkPrec n >> ident
def qN : Parser := fN 5
syntax "zzpn" qN : term
#check (zzpn foo)
structure W where n : Nat
def h (w : W) : Parser := checkPrec w >> ident
def q : Parser := h 5
syntax "zzpu" q : term
#check (zzpu foo)
#check (zzpu)
