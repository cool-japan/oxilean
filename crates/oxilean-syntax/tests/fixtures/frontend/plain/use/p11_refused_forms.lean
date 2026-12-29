import Lean
section
open Lean Parser
def zzbrf1.eq_1 : Parser := symbol "zzirf1"
@[term_parser] def zzbrf1 : Parser := leading_parser "zzkrf1 " >> zzbrf1.eq_1
end
example (zzkrf1 : Nat) : Nat := zzkrf1
section
open Lean Parser
def zzbrf2.eq_1 : Parser := symbol "zzirf2"
@[term_parser] def zzbrf2 : Parser := leading_parser "zzkrf2 " >> ident
end
example (zzkrf2 : Nat) : Nat := zzkrf2
section
open Lean Parser
def zzbrf3.eq_1 : Nat := 1
syntax (name := zzbrf3) "zzkrf3 " ident : term
end
example (zzkrf3 : Nat) : Nat := zzkrf3
section
open Lean Parser
def zzbrf4.eq_def : Nat := 1
@[term_parser] def zzbrf4 : Parser := leading_parser "zzkrf4 " >> ident
end
example (zzkrf4 : Nat) : Nat := zzkrf4
section
open Lean Parser
syntax zzbrf5.eq_1 := "zzirf5"
syntax (name := zzbrf5) "zzkrf5 " zzbrf5.eq_1 : term
end
example (zzkrf5 : Nat) : Nat := zzkrf5
section
open Lean Parser
syntax zzbrf6.eq_def := "zzirf6"
syntax zzbrf6 := "zzjrf6 " zzbrf6.eq_def
syntax "zzkrf6 " zzbrf6 : term
end
example (zzkrf6 : Nat) : Nat := zzkrf6
section
open Lean Parser
unsafe def zzbrf7.alts : Parser := symbol "zzirf7"
@[term_parser] def zzbrf7 : Parser := leading_parser "zzkrf7 " >> zzbrf7.alts
end
example (zzkrf7 : Nat) : Nat := zzkrf7
section
open Lean Parser
unsafe def zzbrf8.w : Nat := 7
@[term_parser] def zzbrf8 : Parser := leading_parser:zzbrf8.w "zzkrf8 " >> ident
end
example (zzkrf8 : Nat) : Nat := zzkrf8
section
open Lean Parser
unsafe def zzgrf9 : Parser := symbol "zzirf9"
@[term_parser] def zzbrf9 : Parser := leading_parser "zzkrf9 " >> zzgrf9
end
example (zzkrf9 : Nat) : Nat := zzkrf9
section
open Lean Parser
unsafe def zzsrf10 : String := "zzkrf10 "
@[term_parser] def zzbrf10 : Parser := leading_parser symbol zzsrf10 >> ident
end
example (zzkrf10 : Nat) : Nat := zzkrf10
section
open Lean Parser
unsafe def zzgrf11 : Parser := symbol "zzirf11"
def zzbrf11 : Parser := "zzjrf11 " >> zzgrf11
syntax "zzkrf11 " zzbrf11 : term
end
example (zzkrf11 : Nat) : Nat := zzkrf11
section
open Lean Parser
unsafe def zzbrf12.p : Parser := symbol "zzirf12"
@[term_parser] unsafe def zzbrf12 : Parser := leading_parser "zzkrf12 " >> zzbrf12.p
end
example (zzkrf12 : Nat) : Nat := zzkrf12
section
open Lean Parser
def termZzkrf13_.eq_1 : Nat := 1
syntax "zzkrf13 " ident : term
end
example (zzkrf13 : Nat) : Nat := zzkrf13
section
open Lean Parser
private def zzbrf14.eq_1 : Nat := 1
@[term_parser] private def zzbrf14 : Parser := leading_parser "zzkrf14 " >> ident
end
example (zzkrf14 : Nat) : Nat := zzkrf14
section
open Lean Parser
theorem zzbrf15.eq_unfold : True := trivial
@[term_parser] def zzbrf15 : Parser := leading_parser "zzkrf15 " >> ident
end
example (zzkrf15 : Nat) : Nat := zzkrf15
section
open Lean Parser
def zzbrf16.eq_1 : Nat := 1
macro (name := zzbrf16) "zzkrf16 " : term => `(0)
end
example (zzkrf16 : Nat) : Nat := zzkrf16
section
open Lean Parser
def zzbrf17.eq_1 : Nat := 1
macro "zzmrf17 " n:ident : command => `(@[term_parser] def $n : Parser := leading_parser "zzkrf17 ")
zzmrf17 zzbrf17
end
example (zzkrf17 : Nat) : Nat := zzkrf17
section
open Lean Parser
def zzxrf18 : Parser := symbol "zzirf18"
def Qrf18.zzxrf18.eq_1 : Nat := 1
def Qrf18.zzxrf18 : Nat := 1
namespace Qrf18
syntax "zzkrf18 " zzxrf18 : term
end Qrf18
end
example (zzkrf18 : Nat) : Nat := zzkrf18
section
open Lean Parser
def zzxrf19 : Parser := symbol "zzirf19"
def Qrf19.zzxrf19.eq_1 : Nat := 1
theorem Qrf19.zzxrf19 : True := trivial
namespace Qrf19
syntax "zzkrf19 " zzxrf19 : term
end Qrf19
end
example (zzkrf19 : Nat) : Nat := zzkrf19
section
open Lean Parser
def zzxrf20 : Parser := symbol "zzirf20"
def Qrf20.zzxrf20.eq_1 : Nat := 1
opaque Qrf20.zzxrf20 : Nat
namespace Qrf20
syntax "zzkrf20 " zzxrf20 : term
end Qrf20
end
example (zzkrf20 : Nat) : Nat := zzkrf20
section
open Lean Parser
def zzxrf21 : Parser := symbol "zzirf21"
def Qrf21.zzxrf21.eq_1 : Nat := 1
def Qrf21.zzxrf21 : Nat := go where go : Nat := 1
namespace Qrf21
syntax "zzkrf21 " zzxrf21 : term
end Qrf21
end
example (zzkrf21 : Nat) : Nat := zzkrf21
section
open Lean Parser
def zzxrf22 : Parser := symbol "zzirf22"
def Qrf22.zzxrf22.eq_1 : Nat := 1
def Qrf22.zzxrf22 : Nat → Nat | 0 => 0 | n+1 => Qrf22.zzxrf22 n
namespace Qrf22
syntax "zzkrf22 " zzxrf22 : term
end Qrf22
end
example (zzkrf22 : Nat) : Nat := zzkrf22
section
open Lean Parser
private def zzbrf23.eq_1 : Parser := symbol "zzirf23"
@[term_parser] def zzbrf23 : Parser := leading_parser "zzkrf23 " >> zzbrf23.eq_1
end
example (zzkrf23 : Nat) : Nat := zzkrf23
section
open Lean Parser
def zzbrf24.eq_2 : Parser := symbol "zzirf24"
def zzbrf24.induct : Parser := symbol "zzjrf24"
@[term_parser] def zzbrf24 : Parser := leading_parser "zzkrf24 " >> zzbrf24.eq_2 >> zzbrf24.induct
end
example (zzkrf24 : Nat) : Nat := zzkrf24
section
open Lean Parser
macro "zzmrf25" : command => `(def zzbrf25.eq_1 : Nat := 1
  @[term_parser] def zzbrf25 : Parser := leading_parser "zzkrf25 ")
zzmrf25
end
example (zzkrf25 : Nat) : Nat := zzkrf25
section
open Lean Parser
def zzxrf26 : Parser := symbol "zzirf26"
def Qrf26.zzxrf26.eq_1 : Nat := 1
axiom Qrf26.zzxrf26 : Nat
namespace Qrf26
syntax "zzkrf26 " zzxrf26 : term
end Qrf26
end
example (zzkrf26 : Nat) : Nat := zzkrf26
section
open Lean Parser
unsafe def zzgrf27 := symbol "zzirf27"
@[term_parser] def zzbrf27 : Parser := leading_parser "zzkrf27 " >> zzgrf27
end
example (zzkrf27 : Nat) : Nat := zzkrf27
section
open Lean Parser
unsafe def zzsrf28 := "zzirf28"
@[term_parser] def zzbrf28 : Parser := leading_parser "zzkrf28 " >> symbol zzsrf28
end
example (zzkrf28 : Nat) : Nat := zzkrf28
section
open Lean Parser
unsafe def zzgrf29 (s : String) : Parser := symbol s
@[term_parser] def zzbrf29 : Parser := leading_parser "zzkrf29 " >> zzgrf29 "zzirf29"
end
example (zzkrf29 : Nat) : Nat := zzkrf29
section
open Lean Parser
unsafe def zznrf30 : Name := `zzkrf30
@[term_parser] def zzbrf30 : Parser := leading_parser "zzkrf30 " >> node zznrf30 ident
end
example (zzkrf30 : Nat) : Nat := zzkrf30
section
open Lean Parser
unsafe def zzsrf31 : String := "zzirf31"
def zztrf31 : String := zzsrf31
@[term_parser] def zzbrf31 : Parser := leading_parser "zzkrf31 " >> symbol zztrf31
end
example (zzkrf31 : Nat) : Nat := zzkrf31
section
open Lean Parser
unsafe def zzgrf32 : TrailingParser := trailing_parser " zzirf32"
@[term_parser] def zzbrf32 : TrailingParser := trailing_parser " zzkrf32 " >> zzgrf32
end
example (zzkrf32 : Nat) : Nat := zzkrf32
section
open Lean Parser
unsafe def zzgrf33 : Parser := symbol "zzirf33"
syntax "zzkrf33 " zzgrf33 : term
end
example (zzkrf33 : Nat) : Nat := zzkrf33
section
open Lean Parser
@[term_parser] unsafe def zzbrf34 : Parser := leading_parser "zzkrf34 " >> ident
end
example (zzkrf34 : Nat) : Nat := zzkrf34
