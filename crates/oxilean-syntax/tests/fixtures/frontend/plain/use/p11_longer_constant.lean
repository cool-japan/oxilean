import Lean
namespace Nlo1
syntax zzblo1.side := &"left" <|> &"right" <|> &"zzilo1"
syntax (name := zzblo1) "zzklo1" "*"? (ppSpace zzblo1.side)? : tactic
macro_rules
  | `(tactic| zzklo1 $[*]? $[$_:zzblo1.side]?) => `(tactic| trivial)
example : True := by zzklo1* left
end Nlo1
example (zzklo1 : Nat) : Nat := zzklo1
namespace Nlo2
syntax zzblo2.rename := ident " zztlo2 " ident
syntax zzblo2.erase := "-" ident
syntax zzblo2.prefix := &"as_prefix " ident
syntax zzblo2 := zzblo2.prefix <|> zzblo2.rename <|> zzblo2.erase
syntax "zzklo2 " "(" zzblo2,+ ")" : term
macro_rules
  | `(zzklo2 ($_:zzblo2,*)) => `(0)
example : Nat := zzklo2 (a zztlo2 b, -c, as_prefix d)
end Nlo2
example (zztlo2 : Nat) : Nat := zztlo2
syntax zzblo3.side := "zzilo3"
macro "zzmlo3 " n:ident : command => `(syntax (name := $n) "zzklo3 " zzblo3.side : term)
zzmlo3 zzblo3
example (zzklo3 : Nat) : Nat := zzklo3
macro "zzmlo4" : command => `(syntax zzblo4.side := "zzilo4"
  syntax (name := zzblo4) "zzklo4 " zzblo4.side : term)
zzmlo4
example (zzklo4 : Nat) : Nat := zzklo4
private syntax zzblo5.side := "zzilo5"
private syntax zzblo5 := zzblo5.side <|> "zzjlo5"
syntax "zzklo5 " zzblo5 : term
local syntax (name := zzclo5) "zznlo5 " zzblo5.side : term
example (zzklo5 : Nat) : Nat := zzklo5
example (zzjlo5 : Nat) : Nat := zzjlo5
example (zznlo5 : Nat) : Nat := zznlo5
syntax zzblo6.side := "zzilo6"
local syntax (name := zzblo6) "zzklo6 " zzblo6.side : term
example (zzklo6 : Nat) : Nat := zzklo6
syntax zzblo7.side := "zzilo7"
macro (name := zzblo7) "zzklo7 " s:zzblo7.side : term => `(0)
example : Nat := zzklo7 zzilo7
example (zzklo7 : Nat) : Nat := zzklo7
namespace Nlo8
open Lean Parser
def zzblo8.alts : Parser := leading_parser "zzilo8 " >> ident
@[term_parser]
def zzblo8 := leading_parser:maxPrec
  ppAllowUngrouped >> "zzklo8 " >> zzblo8.alts
end Nlo8
example (zzklo8 : Nat) : Nat := zzklo8
example (zzilo8 : Nat) : Nat := zzilo8
namespace Nlo9
open Lean Parser
private def zzblo9.alts : Parser := leading_parser "zzilo9 " >> ident
@[term_parser] def zzblo9 : Parser := leading_parser "zzklo9 " >> zzblo9.alts
end Nlo9
example (zzklo9 : Nat) : Nat := zzklo9
example (zzilo9 : Nat) : Nat := zzilo9
namespace Nlo11
open Lean Parser
def zzblo11.alts : Parser := leading_parser "zzilo11 "
mutual
@[term_parser] def zzblo11 : Parser := leading_parser "zzklo11 " >> zzblo11.alts
@[term_parser] def zzclo11 : Parser := leading_parser "zznlo11 " >> zzblo11.alts
end
end Nlo11
example (zzklo11 : Nat) : Nat := zzklo11
example (zznlo11 : Nat) : Nat := zznlo11
namespace Nlo12
open Lean Parser
def zzblo12.alts : Parser := leading_parser "zzilo12 "
@[term_parser] def zzblo12 : Parser := leading_parser "zzklo12 " >> zzblo12.alts >> zzblo12
end Nlo12
example (zzklo12 : Nat) : Nat := zzklo12
namespace Nlo13
open Lean Parser
@[term_parser] def zzblo13 : Parser := leading_parser "zzklo13 " >> zzblo13.alts
def zzblo13.alts : Parser := leading_parser "zzilo13 "
end Nlo13
example (zzklo13 : Nat) : Nat := zzklo13
namespace Alo14
end Alo14
namespace Nlo14
open Lean Parser Alo14
mutual
def _root_.Alo14.zzblo14.alts : Parser := leading_parser "zzilo14 "
@[term_parser] def zzblo14 : Parser := leading_parser "zzklo14 " >> zzblo14.alts
end
end Nlo14
example (zzklo14 : Nat) : Nat := zzklo14
def zzblo15.alts : Lean.Parser.Parser := Lean.Parser.symbol "zzilo15"
macro "zzmlo15" : command => `(@[term_parser] def zzblo15 : Lean.Parser.Parser :=
  leading_parser "zzklo15 " >> zzblo15.alts)
zzmlo15
example (zzklo15 : Nat) : Nat := zzklo15
