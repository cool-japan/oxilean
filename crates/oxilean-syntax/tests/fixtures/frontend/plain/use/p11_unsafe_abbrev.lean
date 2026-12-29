import Lean
unsafe def zzbun2 : Lean.ParserDescr := Lean.ParserDescr.symbol "zziun2"
syntax zzxun2 := zzbun2
syntax "zzkun2 " zzxun2 : term
example (zzkun2 : Nat) : Nat := zzkun2
