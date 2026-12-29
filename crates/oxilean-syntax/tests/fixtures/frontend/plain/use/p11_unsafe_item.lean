import Lean
unsafe def zzbun1 : Lean.ParserDescr := Lean.ParserDescr.symbol "zziun1"
syntax "zzkun1 " zzbun1 : term
example (zzkun1 : Nat) : Nat := zzkun1
