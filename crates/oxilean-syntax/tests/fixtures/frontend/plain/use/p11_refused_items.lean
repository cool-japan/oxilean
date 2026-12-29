import Lean
namespace Nar1
def optional := id (Lean.Parser.symbol "zzvar1")
syntax "zzkar1 " optional : term
end Nar1
example (zzkar1 : Nat) : Nat := zzkar1
macro "zzmar2" : command => `(def many := id (Lean.Parser.symbol "zzvar2")
  syntax "zzkar2 " many : term)
zzmar2
example (zzkar2 : Nat) : Nat := zzkar2
namespace Nar3
def optional := id (Lean.Parser.symbol "zzvar3")
macro "zzkar3 " optional : term => `(0)
macro "zzcar3 " a:optional : term => `(0)
end Nar3
example (zzkar3 : Nat) : Nat := zzkar3
example (zzcar3 : Nat) : Nat := zzcar3
namespace Nar4
def optional := id (Lean.Parser.symbol "zzvar4")
syntax "zzkar4 " optional : term in
syntax zzbar4 := "zziar4" in
#check 1
end Nar4
example (zzkar4 : Nat) : Nat := zzkar4
namespace Nar5
def optional := id (Lean.Parser.symbol "zzvar5")
syntax "zzkar5 " optional : term in
#check 1
end Nar5
example (zzkar5 : Nat) : Nat := zzkar5
unsafe def zzbun1 : Lean.ParserDescr := Lean.ParserDescr.symbol "zziun1"
syntax "zzkun1 " zzbun1 : term
example (zzkun1 : Nat) : Nat := zzkun1
unsafe def zzbun2 : Lean.ParserDescr := Lean.ParserDescr.symbol "zziun2"
syntax zzxun2 := zzbun2
syntax "zzkun2 " zzxun2 : term
example (zzkun2 : Nat) : Nat := zzkun2
open Lean Parser in
unsafe def zzbun3 : Parser := symbol "zziun3"
syntax "zzkun3 " zzbun3 : term
example (zzkun3 : Nat) : Nat := zzkun3
unsafe def zzbun4 : Lean.ParserDescr := Lean.ParserDescr.symbol "zziun4"
macro "zzkun4 " zzbun4 : term => `(0)
example (zzkun4 : Nat) : Nat := zzkun4
macro "zzmun5" : command => `(unsafe def zzbun5 : Lean.ParserDescr := Lean.ParserDescr.symbol "zziun5"
  syntax "zzkun5 " zzbun5 : term)
zzmun5
example (zzkun5 : Nat) : Nat := zzkun5
private unsafe def zzbun6 : Lean.ParserDescr := Lean.ParserDescr.symbol "zziun6"
syntax "zzkun6 " zzbun6 : term
example (zzkun6 : Nat) : Nat := zzkun6
