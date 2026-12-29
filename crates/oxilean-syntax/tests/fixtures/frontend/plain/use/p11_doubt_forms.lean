import Lean
section
open Lean Parser
def Adb1.zzbdb1.alts (s : String) : Parser := symbol s
def Bdb1.zzbdb1.alts (s : String) : String := s
open Adb1 Bdb1 in
@[term_parser] def zzbdb1 : Parser := leading_parser "zzkdb1 " >> zzbdb1.alts "zzidb1"
end
example (zzkdb1 : Nat) : Nat := zzkdb1
section
open Lean Parser
def Adb2.zzbdb2.alts (s : String) : Parser := symbol s
def Bdb2.zzbdb2.alts (s : String) : String := s
open Adb2 Bdb2 in
def zzbdb2 := zzbdb2.alts "zzidb2"
syntax "zzkdb2 " zzbdb2 : term
end
example (zzkdb2 : Nat) : Nat := zzkdb2
section
open Lean Parser
def zzbdb3.casesOn : Parser := symbol "zzidb3"
inductive Ndb3.zzbdb3 | mk
namespace Ndb3.Mdb3
@[term_parser] def zzbdb3 : Parser := leading_parser "zzkdb3 " >> zzbdb3.casesOn
end Ndb3.Mdb3
end
example (zzkdb3 : Nat) : Nat := zzkdb3
section
open Lean Parser
def zzbdb4.eq_1 : Parser := symbol "zzidb4"
def Ndb4.zzbdb4 : Nat := 1
namespace Ndb4.Mdb4
@[term_parser] def zzbdb4 : Parser := leading_parser "zzkdb4 " >> zzbdb4.eq_1
end Ndb4.Mdb4
end
example (zzkdb4 : Nat) : Nat := zzkdb4
section
open Lean Parser
def zzbdb5.casesOn : Parser := symbol "zzidb5"
namespace Ndb5
private inductive zzbdb5 | mk
end Ndb5
namespace Ndb5.Mdb5
@[term_parser] def zzbdb5 : Parser := leading_parser "zzkdb5 " >> zzbdb5.casesOn
end Ndb5.Mdb5
end
example (zzkdb5 : Nat) : Nat := zzkdb5
section
open Lean Parser
def zzbdb6.toAdb6 : Parser := symbol "zzidb6"
class Adb6 (n : Nat) where a : Nat
class Ndb6.zzbdb6 (n : Nat) extends Adb6 n where b : Nat
namespace Ndb6.Mdb6
@[term_parser] def zzbdb6 : Parser := leading_parser "zzkdb6 " >> zzbdb6.toAdb6
end Ndb6.Mdb6
end
example (zzkdb6 : Nat) : Nat := zzkdb6
section
open Lean Parser
def zzbdb7.go : Parser := symbol "zzidb7"
def Ndb7.zzbdb7 : Nat → Nat := go where go : Nat → Nat := fun x => x
namespace Ndb7.Mdb7
@[term_parser] def zzbdb7 : Parser := leading_parser "zzkdb7 " >> zzbdb7.go
end Ndb7.Mdb7
end
example (zzkdb7 : Nat) : Nat := zzkdb7
section
open Lean Parser
def zzgdb8.casesOn : Parser := symbol "zzidb8"
inductive Ndb8.zzgdb8 | mk
namespace Ndb8.Mdb8
@[term_parser] def zzbdb8 : Parser := leading_parser "zzkdb8 " >> zzgdb8.casesOn
end Ndb8.Mdb8
end
example (zzkdb8 : Nat) : Nat := zzkdb8
section
open Lean Parser
def zzgdb9.eq_1 : Parser := symbol "zzidb9"
def Ndb9.zzgdb9 : Nat := 1
namespace Ndb9.Mdb9
@[term_parser] def zzbdb9 : Parser := leading_parser "zzkdb9 " >> zzgdb9.eq_1
end Ndb9.Mdb9
end
example (zzkdb9 : Nat) : Nat := zzkdb9
section
open Lean Parser
def zzgdb10.casesOn : Nat := 65
inductive Ndb10.zzgdb10 | mk
namespace Ndb10.Mdb10
def zzldb10 : Nat := zzgdb10.casesOn
@[term_parser] def zzbdb10 : Parser := leading_parser:zzldb10 "zzkdb10 " >> ident
end Ndb10.Mdb10
end
example (zzkdb10 : Nat) : Nat := zzkdb10
section
open Lean Parser
def zzgdb11.casesOn : String := "zzidb11"
inductive Ndb11.zzgdb11 | mk
namespace Ndb11.Mdb11
def zzsdb11 : String := zzgdb11.casesOn
@[term_parser] def zzbdb11 : Parser := leading_parser "zzkdb11 " >> symbol zzsdb11
end Ndb11.Mdb11
end
example (zzkdb11 : Nat) : Nat := zzkdb11
section
open Lean Parser
def zzbdb12.formatter : Parser := symbol "zzidb12"
syntax (name := Ndb12.zzbdb12) "zzjdb12 " : term
namespace Ndb12.Mdb12
@[term_parser] def zzbdb12 : Parser := leading_parser "zzkdb12 " >> zzbdb12.formatter
end Ndb12.Mdb12
end
example (zzkdb12 : Nat) : Nat := zzkdb12
section
open Lean Parser
namespace Ndb13
def Ndb13.zzbdb13.alts : Parser := symbol "zzidb13"
@[term_parser] def Ndb13.zzbdb13 : Parser := leading_parser "zzkdb13 " >> Ndb13.zzbdb13.alts
@[term_parser] def Ndb13.zzcdb13 : Parser := leading_parser "zzldb13 " >> zzbdb13.alts
end Ndb13
end
example (zzkdb13 : Nat) : Nat := zzkdb13
example (zzldb13 : Nat) : Nat := zzldb13
section
open Lean Parser
def Adb14.zzbdb14.alts : Parser := symbol "zzidb14"
def Adb14.zzbdb14 : Parser := symbol "zzjdb14"
namespace Ndb14
open Adb14 (zzbdb14)
@[term_parser] def zzbdb14 : Parser := leading_parser "zzkdb14 " >> zzbdb14.alts
end Ndb14
end
example (zzkdb14 : Nat) : Nat := zzkdb14
section
open Lean Parser
namespace Adb15
def zzbdb15.alts : Parser := symbol "zzidb15"
end Adb15
namespace Ndb15
export Adb15 (zzbdb15.alts)
@[term_parser] def zzbdb15 : Parser := leading_parser "zzkdb15 " >> zzbdb15.alts
end Ndb15
end
example (zzkdb15 : Nat) : Nat := zzkdb15
section
open Lean Parser
def zzbdb16.eq_def : Parser := symbol "zzidb16"
namespace Ndb16
@[term_parser] def zzbdb16 : Parser := leading_parser "zzkdb16 " >> zzbdb16.eq_def
end Ndb16
end
example (zzkdb16 : Nat) : Nat := zzkdb16
section
open Lean in
@[term_parser] def Parser : Lean.Parser.Parser := leading_parser "zzkdb17 " >> Parser.symbol "zzidb17"
end
example (zzkdb17 : Nat) : Nat := zzkdb17
section
open Lean Parser
def zzgdb18.casesOn : Parser := symbol "zzidb18"
inductive Ndb18.zzgdb18 | mk
namespace Ndb18.Mdb18
def zzbdb18 := zzgdb18.casesOn
syntax "zzkdb18 " zzbdb18 : term
end Ndb18.Mdb18
end
example (zzkdb18 : Nat) : Nat := zzkdb18
section
open Lean Parser
inductive Ndb19 | mk
namespace Ndb19
def zzgdb19 (casesOn : Parser) : Parser := casesOn
@[term_parser] def zzbdb19 : Parser := leading_parser "zzkdb19 " >> zzgdb19 ident
end Ndb19
end
example (zzkdb19 : Nat) : Nat := zzkdb19
