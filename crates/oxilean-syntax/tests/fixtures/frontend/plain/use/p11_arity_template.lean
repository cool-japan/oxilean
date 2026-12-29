import Lean
macro "zzmar2" : command => `(def many := id (Lean.Parser.symbol "zzvar2")
  syntax "zzkar2 " many : term)
zzmar2
example (zzkar2 : Nat) : Nat := zzkar2
