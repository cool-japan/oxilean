import Lean
section
open Lean Parser in
@[command_parser] def zzpA : Parser := node `zzkA (symbol "zzoldA")
scoped macro (name := zzkA) "zznewA" : command => `(notation "zztA" => 0)
zzoldA
example (zztA : Nat) : Nat := zztA
end
section
open Lean Parser in
@[command_parser] def zzpB : Parser := node `zzkB (symbol "zzoldB")
macro (name := zzkB) "zznewB" : command => `(notation "zztB" => 0)
zzoldB
example (zztB : Nat) : Nat := zztB
end
section
open Lean Parser in
@[command_parser] def zzpC : Parser := node `zzkC (symbol "zzoldC")
open Lean Elab Command in
scoped elab (name := zzkC) "zznewC" : command => do elabCommand (← `(notation "zztC" => 0))
zzoldC
example (zztC : Nat) : Nat := zztC
end
section
syntax (name := zzkD) "zzoldD" : command
scoped macro (name := zzkD) "zznewD" : command => `(notation "zztD" => 0)
zzoldD
example (zztD : Nat) : Nat := zztD
end
section
open Lean Parser in
@[command_parser] private def zzkE : Parser := node `zzkE (symbol "zzoldE")
macro (name := zzkE) "zznewE" : command => `(notation "zztE" => 0)
zzoldE
example (zztE : Nat) : Nat := zztE
example (zznewE : Nat) : Nat := zznewE
end
section
syntax (name := zzkF) "zzoldF" : command
local macro (name := zzkF) "zznewF" : command => `(notation "zztF" => 0)
zzoldF
example (zztF : Nat) : Nat := zztF
example (zznewF : Nat) : Nat := zznewF
end
section
local syntax (name := zzkG) "zzoldG" : command
macro (name := zzkG) "zznewG" : command => `(notation "zztG" => 0)
zzoldG
example (zztG : Nat) : Nat := zztG
example (zznewG : Nat) : Nat := zznewG
end
section
syntax (name := zzkI) "zzoldI " term : command
macro "zzmkI " n:ident : command => `(notation (name := $n) "zznewI" => 0)
zzmkI zzkI
zzoldI 1
example (zznewI : Nat) : Nat := zznewI
end
section
namespace N11
syntax (name := _root_.zzkK) "zzoldK" : command
macro (name := _root_.zzkK) "zznewK" : command => `(notation "zztK" => 0)
zzoldK
end N11
example (zztK : Nat) : Nat := zztK
end
section
syntax (name := zzkL) "zzoldL" : command
namespace N12
macro (name := _root_.zzkL) "zznewL" : command => `(notation "zztL" => 0)
end N12
zzoldL
example (zztL : Nat) : Nat := zztL
example (zznewL : Nat) : Nat := zznewL
end
section
def zzkN : Nat := 1
binder_predicate (name := zzkN) x " zznewN " y:term => `($x > $y)
example (zznewN : Nat) : Nat := zznewN
end
section
open Lean Parser in
@[term_parser] def zzp21 : Parser := node `zzk21 (symbol "zzold21")
scoped notation (name := zzk21) "zznew21" => 0
example : Nat := zzold21
example (zznew21 : Nat) : Nat := zznew21
end
section
open Lean Parser in
@[command_parser] def zzp22 : Parser := node `zzk22 (symbol "zzold22" >> optional (symbol "zzopt22"))
scoped macro (name := zzk22) "zznew22" : command => `(syntax "zzt22" : term)
zzold22
example (zzt22 : Nat) : Nat := zzt22
end
section
namespace N23
open Lean Parser in
@[command_parser] def zzp23 : Parser := node `zzk23 (symbol "zzold23")
end N23
scoped macro (name := zzk23) (priority := high) "zznew23" : command => `(notation "zzt23" => 0)
zzold23
example (zzt23 : Nat) : Nat := zzt23
example (zznew23 : Nat) : Nat := zznew23
end
section
open Lean Parser in
@[command_parser] def zzp24 : Parser := node `zzk24 (symbol "zzold24")
macro_rules (kind := zzk24)
  | _ => `(notation "zztA24" => 0)
scoped macro (name := zzk24) "zznew24" : command => `(notation "zztB24" => 0)
zzold24
example (zztA24 : Nat) : Nat := zztA24
example (zztB24 : Nat) : Nat := zztB24
end
section
namespace A1
syntax zzs1 := "zzina1"
end A1
open A1 in
macro (name := zzs1) "zzma1" : command => `(syntax "zzka1 " zzs1 : term)
zzma1
example : Nat := zzka1 zzina1
example : Nat := zzka1 zzma1
end
section
namespace N2
macro (name := ident) "zzma2" : command => `(syntax "zzka2 " ident : term)
end N2
zzma2
example : Nat := zzka2 zzma2
example : Nat := zzka2 foo
end
section
declare_syntax_cat zzs3
syntax "zzina3" : zzs3
macro (name := zzs3) "zzma3" : command => `(syntax "zzka3 " zzs3 : term)
zzma3
example : Nat := zzka3 zzma3
example : Nat := zzka3 zzina3
end
section
syntax N4.commandZzma4 := "zzina4"
namespace N4b
macro "zzma4" : command => `(syntax "zzka4 " commandZzma4 : term)
end N4b
zzma4
open N4 in
example : Nat := zzka4 zzma4
example : Nat := zzka4 zzina4
end
section
syntax c5 := "zzina5"
syntax X5.c5 := "zzinb5"
namespace N5
macro (name := X5.c5) "zzma5" : command => `(syntax "zzka5 " c5 : term
  syntax "zzkb5 " X5.c5 : term)
end N5
zzma5
example : Nat := zzka5 zzina5
example : Nat := zzka5 zzma5
example : Nat := zzkb5 zzma5
example : Nat := zzkb5 zzinb5
end
section
namespace N6
namespace N6
syntax zzs6 := "zzina6"
end N6
macro (name := _root_.zzs6) "zzma6" : command => `(syntax "zzka6 " zzs6 : term)
end N6
zzma6
example : Nat := zzka6 zzma6
example : Nat := zzka6 zzina6
end
section
syntax N7.zzs7 := "zzina7"
open N7 in
scoped macro (name := zzs7) "zzma7" : command => `(syntax "zzka7 " zzs7 : term)
macro "zzmb7" : command => `(syntax "zzkb7 " zzs7 : term)
zzmb7
example (zzkb7 : Nat) : Nat := zzkb7
end
section
namespace A9
syntax zzs9 := "zzina9"
end A9
namespace N9
export A9 (zzs9)
macro (name := zzs9) "zzma9" : command => `(syntax "zzka9 " zzs9 : term)
end N9
zzma9
example : Nat := zzka9 zzma9
example : Nat := zzka9 zzina9
end
section
syntax zzs10 := "zzina10"
namespace N10
macro (name := zzs10) "zzma10 " zzs10 : command => `(syntax "zzka10 " zzs10 : term)
end N10
zzma10 zzina10
example : Nat := zzka10 zzina10
example : Nat := zzka10 zzma10 zzina10
end
section
namespace N11a
syntax zzs11 := "zzina11"
namespace B
macro (name := zzs11) "zzma11" : command => `(syntax "zzka11 " zzs11 : term)
end B
macro (name := B.zzs11b) "zzmb11" : command => `(syntax "zzkb11 " zzs11 : term)
end N11a
zzma11
zzmb11
example : Nat := zzka11 zzma11
example : Nat := zzka11 zzina11
example : Nat := zzkb11 zzina11
example : Nat := zzkb11 zzma11
end
section
namespace N12a
namespace C
syntax zzs12 := "zzina12"
end C
open C
macro (name := zzs12) "zzma12" : command => `(syntax "zzka12 " zzs12 : term)
end N12a
zzma12
example : Nat := zzka12 zzma12
example : Nat := zzka12 zzina12
end
section
namespace N13a
scoped macro (name := zzs13) "zzma13" : command => `(syntax "zzka13 " zzs13 : term)
zzma13
end N13a
example : Nat := zzka13 zzma13
example (zzma13 : Nat) : Nat := zzma13
end
section
namespace N14
macro (name := zzs14) "zzma14" : command => `(syntax "zzka14 " zzs14 : term)
end N14
namespace N14
namespace M
syntax zzs14 := "zzina14"
macro "zzmb14" : command => `(syntax "zzkb14 " zzs14 : term)
end M
macro "zzmc14" : command => `(syntax "zzkc14 " zzs14 : term)
end N14
zzma14
zzmb14
zzmc14
example : Nat := zzka14 zzma14
example : Nat := zzkb14 zzina14
example : Nat := zzkc14 zzma14
example : Nat := zzkc14 zzina14
end
section
private syntax zzs15 := "zzina15"
namespace N15
local macro (name := zzs15) "zzma15" : command => `(syntax "zzka15 " zzs15 : term)
zzma15
end N15
macro "zzmb15" : command => `(syntax "zzkb15 " zzs15 : term)
zzmb15
example : Nat := zzka15 zzma15
example : Nat := zzka15 zzina15
example : Nat := zzkb15 zzina15
end
section
syntax zzs16 := "zzina16"
namespace N16a
macro (name := zzs16) "zzma16" : command => `(syntax "zzka16 " (zzs16 <|> "zzalt16") : term
  syntax "zzkb16 " zzs16,+ : term
  syntax "zzkc16 " many1(zzs16) : term)
end N16a
zzma16
example : Nat := zzka16 zzma16
example : Nat := zzka16 zzina16
example : Nat := zzkb16 zzma16
example : Nat := zzkb16 zzina16
example : Nat := zzkc16 zzma16
example : Nat := zzkc16 zzina16
end
section
syntax zzs17 := "zzina17"
namespace N17
macro (name := zzs17) "zzma17" : command => `(syntax zzab17 := zzs17
  syntax "zzka17 " zzab17 : term)
end N17
zzma17
example : Nat := zzka17 zzma17
example : Nat := zzka17 zzina17
end
section
syntax zzs18 := "zzina18"
namespace N18
macro (name := zzs18) "zzma18" : command => `(notation "zzunused18" => 1
  syntax (name := zzq18) "zzka18 " zzs18 : term)
end N18
zzma18
example : Nat := zzka18 zzma18
example : Nat := zzka18 zzina18
end
section
syntax zzs19 := "zzina19"
namespace N19
macro (name := P.zzs19) "zzma19" : command => `(syntax "zzka19 " zzs19 : term)
open P in
macro (name := P.zzt19) "zzmb19" : command => `(syntax "zzkb19 " zzt19 : term)
open P
macro (name := P.zzu19) "zzmc19" : command => `(syntax "zzkc19 " zzu19 : term)
end N19
zzma19
zzmb19
zzmc19
example : Nat := zzka19 zzina19
example : Nat := zzka19 zzma19
example : Nat := zzkb19 zzmb19
example : Nat := zzkc19 zzmc19
end
section
namespace E1
def f : Nat := 1 where zzq1 : Lean.Parser.Parser := Lean.Parser.symbol "zzv1"
namespace f
macro "zzme1 " n:ident : command => `(def $n := zzq1)
end f
end E1
zzme1 zzx1
syntax "zzke1 " zzx1 : term
example (zzke1 : Nat) : Nat := zzke1
end
section
namespace E3
def f : Nat := 1 where zzq3 : Lean.Parser.Parser := Lean.Parser.symbol "zzv3"
namespace f
macro "zzme3 " n:ident : command => `(def $n := zzq3)
macro "zzmf3 " n:ident : command => `(@[term_parser] def $n : Lean.Parser.Parser := leading_parser "zzkg3 " >> zzq3)
end f
end E3
def zzq3 : Lean.Parser.Parser := Lean.Parser.symbol "zzw3"
zzme3 zzx3
syntax "zzke3 " zzx3 : term
example : Nat := zzke3 zzv3
example : Nat := zzke3 zzw3
end
section
namespace E4
def f : Nat := 1 where zzq4 : Lean.Parser.Parser := Lean.Parser.symbol "zzv4"
namespace f
macro "zzmf4 " n:ident : command => `(@[term_parser] def $n : Lean.Parser.Parser := leading_parser "zzkg4 " >> zzq4)
end f
end E4
def zzq4 : Lean.Parser.Parser := Lean.Parser.symbol "zzw4"
zzmf4 zzy4
example : Nat := zzkg4 zzv4
example : Nat := zzkg4 zzw4
end
section
namespace E5
def f : Nat := 1 where Zzt5 : Type := Lean.Parser.Parser
namespace f
macro "zzme5 " n:ident : command => `(def $n : Zzt5 := Lean.Parser.symbol "zzv5")
end f
end E5
zzme5 zzx5
syntax "zzke5 " zzx5 : term
example (zzke5 : Nat) : Nat := zzke5
end
section
namespace E7
def f : Nat := 1 where zzq7 : Lean.Parser.Parser := Lean.Parser.symbol "zzv7"
namespace f
macro "zzme7" : command => `(def zzx7 := zzq7
  syntax "zzke7 " zzx7 : term)
end f
end E7
zzme7
example (zzke7 : Nat) : Nat := zzke7
end
section
macro "zzme11" : command => `(def zzx11 := id (Lean.Parser.symbol "zzv11")
  syntax "zzke11 " zzx11 : term)
zzme11
example (zzke11 : Nat) : Nat := zzke11
end
section
macro "zzme12" : command => `(opaque zzx12 : Lean.Parser.Parser := Lean.Parser.symbol "zzv12"
  syntax "zzke12 " zzx12 : term)
zzme12
example (zzke12 : Nat) : Nat := zzke12
end
section
def zzx13 := id (Lean.Parser.symbol "zzv13")
syntax "zzke13 " zzx13 : term
example (zzke13 : Nat) : Nat := zzke13
end
section
namespace E16
def f : Nat := 1 where zzq16 : Lean.Parser.Parser := Lean.Parser.symbol "zzv16"
namespace f
macro "zzme16" : command => `(def zzq16 : Lean.Parser.Parser := Lean.Parser.symbol "zzw16"
  @[term_parser] def zzd16 : Lean.Parser.Parser := leading_parser "zzke16 " >> zzq16)
end f
end E16
zzme16
example (zzke16 : Nat) : Nat := zzke16
end
section
namespace E17
def f : Nat := 1 where p : Lean.Parser.Parser := Lean.Parser.symbol "zzv17"
namespace f
macro "zzme17 " n:ident : command => `(def $n (p : Lean.Parser.Parser) : Lean.Parser.Parser := Lean.Parser.many p)
end f
end E17
zzme17 zzx17
@[term_parser] def zzd17 : Lean.Parser.Parser := leading_parser "zzke17 " >> zzx17 (Lean.Parser.symbol "zzw17")
example : Nat := zzke17 zzw17 zzw17
example : Nat := zzke17 zzv17
end
section
namespace R2a
structure S where x : Nat deriving Repr
end R2a
namespace B2
syntax instReprS := "zzin2r"
end B2
open B2 R2a
macro "zzm2r" : command => `(syntax "zzk2r " instReprS : term)
zzm2r
example : Nat := zzk2r zzin2r
end
section
namespace R5a
inductive T | a
end R5a
namespace T
syntax casesOn := "zzin5r"
end T
open R5a (T)
macro "zzm5r" : command => `(syntax "zzk5r " T.casesOn : term)
zzm5r
example : Nat := zzk5r zzin5r
end
section
syntax instReprS8 := "zzin8r"
namespace R8
private structure S8 where x : Nat deriving Repr
macro "zzm8r" : command => `(syntax "zzk8r " instReprS8 : term)
end R8
zzm8r
example (zzk8r : Nat) : Nat := zzk8r
end
section
syntax zzfld := "zzin12r"
namespace R12
structure S12 where zzfld : Nat
structure T12 extends S12
namespace T12
macro "zzm13r" : command => `(syntax "zzk13r " zzfld : term)
end T12
end R12
zzm13r
example : Nat := zzk13r zzin12r
example : Nat := zzk13r 0
end
section
scoped macro (name := num) "zznew20" : prec => `(prec| max)
syntax:60 "zzke20 " term : term
example (zzke20 : Nat) : Nat := zzke20
end
