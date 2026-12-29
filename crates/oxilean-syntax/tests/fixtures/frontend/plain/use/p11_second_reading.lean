import Lean
import KMf
section
namespace N
macro (name := X.c) "zzkKg" : command => `(notation "zztKg" => 0)
zzkKg
end N
example (zztKg : Nat) : Nat := zztKg
end
section
syntax zzsv1 := "zzinv1"
variable (zzsv1 : Nat) in
syntax "zzkv1 " zzsv1 : term
example (zzkv1 : Nat) : Nat := zzkv1
end
section
macro (name := instReprSv3) "zzmv3" : command => `(syntax "zzkv3 " instReprSv3 : term)
namespace Nv3
structure Sv3 where x : Nat deriving Repr
zzmv3
end Nv3
example (zzkv3 : Nat) : Nat := zzkv3
end
section
syntax instReprSv4 := "zzinv4"
macro "zzmv4" : command => `(syntax "zzkv4 " instReprSv4 : term)
namespace Nv4
structure Sv4 where x : Nat deriving Repr
zzmv4
end Nv4
example (zzkv4 : Nat) : Nat := zzkv4
end
section
def zzxu5 := id (Lean.Parser.symbol "zzvu5")
syntax zzyu5 := "zzinu5" in
syntax "zzku5 " zzxu5 : term
example (zzku5 : Nat) : Nat := zzku5
end
section
namespace Au6
def zzxu6 := id (Lean.Parser.symbol "zzva6")
end Au6
namespace Bu6
def zzxu6 : Lean.Parser.Parser := Lean.Parser.symbol "zzvb6"
end Bu6
open Au6 Bu6 in
syntax "zzku6 " zzxu6 : term
example (zzku6 : Nat) : Nat := zzku6
end
section
namespace Nu17
def num := id (Lean.Parser.symbol "zzvu17")
syntax "zzku17 " num : term
end Nu17
example : Nat := zzku17 5
example : Nat := zzku17 zzvu17
end
section
namespace Au18
def zzxu18 := id (Lean.Parser.symbol "zzva18")
end Au18
namespace Bu18
def zzxu18 : Lean.Parser.Parser := Lean.Parser.symbol "zzvb18"
end Bu18
open Au18 Bu18 in
macro "zzku18 " zzxu18 : term => `(0)
example (zzku18 : Nat) : Nat := zzku18
end
section
syntax zzau7 := "zzinu7"
namespace Nu7
syntax zzau7 := "zzinz7" in
syntax "zzku7 " zzau7 : term
end Nu7
example : Nat := zzku7 zzinu7
example : Nat := zzku7 zzinz7
end
section
syntax zzau9 := "zzinu9" in
syntax "zzku9 " zzau9 : term
example (zzku9 : Nat) : Nat := zzku9
end
section
namespace Pu3
syntax zziu3 := "zzinu3"
end Pu3
open Lean Parser in
@[command_parser] def zzpu3 : Parser := node `zzkku3 (symbol "zzoldu3")
open Pu3 in
scoped macro (name := zzkku3) "zznewu3" zziu3 : command => `(notation "zztu3" => 0)
zzoldu3
example (zztu3 : Nat) : Nat := zztu3
end
section
namespace Pu2
syntax zziu2 := "zzinu2"
end Pu2
open Lean Parser in
@[command_parser] def zzpu2 : Parser := node `zzkku2 (symbol "zzoldu2")
def zzkku2 : Nat := 0
open Pu2 in
macro (name := zzkku2) "zznewu2" zziu2 : command => `(notation "zztu2" => 0)
zzoldu2
example (zztu2 : Nat) : Nat := zztu2
end
section
open Lean Parser in
@[command_parser] def zzpu12 : Parser := node `Xu12.zzkku12 (symbol "zzoldu12")
scoped macro (name := Xu12.zzkku12) "zznewu12" : command => `(notation "zztu12" => 0)
zzoldu12
example (zztu12 : Nat) : Nat := zztu12
end
section
scoped macro (name := zzkku14) "zznewu14" : command => `(notation "zztu14" => 0)
syntax (name := zzkku14b) "zzoldu14" : command
example (zztu14 : Nat) : Nat := zztu14
example (zznewu14 : Nat) : Nat := zznewu14
end
section
syntax zzra1 := "zzinr1"
namespace Nr1
syntax (name := _root_.Qr1.zzra1) "zzkr1 " zzra1 : term
end Nr1
example (zzkr1 : Nat) : Nat := zzkr1
end
section
namespace Ar2
syntax zzra2 := "zzinr2"
end Ar2
export Ar2 (zzra2)
syntax "zzkr2 " zzra2 : term
example (zzkr2 : Nat) : Nat := zzkr2
end
section
namespace Ar3
syntax zzra3 := "zzinr3"
syntax (name := Ar3.zzkkr3) "zzkr3 " zzra3 : term
end Ar3
example (zzkr3 : Nat) : Nat := zzkr3
end
section
namespace Ar7
syntax zzra7 := "zzinr7"
end Ar7
open Ar7 renaming zzra7 → zzrb7 in
syntax "zzkr7 " zzrb7 : term
example (zzkr7 : Nat) : Nat := zzkr7
end
section
namespace Ar8
syntax zzra8 := "zzinr8"
end Ar8
section
variable (zzra8 : Nat)
syntax "zzkr8 " Ar8.zzra8 : term
end
example (zzkr8 : Nat) : Nat := zzkr8
end
section
namespace Nr9
syntax zzra9 := "zzinr9"
syntax (name := Qr9.zzra9) "zzkr9 " zzra9 : term
end Nr9
example (zzkr9 : Nat) : Nat := zzkr9
end
section
syntax Br4.zzra4 := "zzinr4"
namespace Ar4
syntax Br4.zzrb4 := "zzinq4"
def Br4.Br4.zzra4 : Nat := 0
syntax (name := Br4.zzkkr4) "zzkr4 " Br4.zzra4 : term
end Ar4
example (zzkr4 : Nat) : Nat := zzkr4
end
section
syntax Sr5.zzra5 := "zzinr5"
namespace Ar5
section
variable (Sr5 : Nat)
syntax "zzkr5 " Sr5.zzra5 : term
end
end Ar5
example (zzkr5 : Nat) : Nat := zzkr5
end
section
syntax zzra6 := "zzinr6"
namespace Ar6
def zzra6 : Nat := 0
end Ar6
open Ar6 in
syntax "zzkr6 " (_root_.zzra6)? sepBy(_root_.zzra6, ",") : term
example (zzkr6 : Nat) : Nat := zzkr6
end
section
section
variable (x : zzau8 → Nat)
syntax zzau8 := "zzinu8"
syntax "zzku8 " zzau8 : term
end
example (zzku8 : Nat) : Nat := zzku8
end
section
section
variable (x : zzau10 → Nat)
syntax zzau10 := "zzinu10"
syntax "zzku10 " "zzword10" : term
end
example (zzku10 : Nat) : Nat := zzku10
end
section
syntax zzwa1 := "zzinw1"
macro "zzsm1" : stx => `(stx| zzwa1)
syntax "zzkw1 " zzsm1 : term
example (zzkw1 : Nat) : Nat := zzkw1
end
section
syntax zzwa2 := "zzinw2"
macro "zzsm2" : stx => `(stx| zzwa2)
namespace Nw2
syntax zzwa2 := "zzinx2"
syntax "zzkw2 " zzsm2 : term
end Nw2
example : Nat := zzkw2 zzinw2
example : Nat := zzkw2 zzinx2
end
section
syntax zzwa5 := "zzinw5"
macro "zzma5 " x:ident : command => `(syntax $x:ident := zzwa5)
namespace Nw5
syntax zzwa5 := "zzinx5"
zzma5 zzwb5
end Nw5
syntax "zzkw5 " Nw5.zzwb5 : term
example : Nat := zzkw5 zzinw5
example : Nat := zzkw5 zzinx5
end
section
syntax zzwa3 := "zzinw3"
macro "zzsm3" : stx => `(stx| zzwa3)
namespace Nw3
def zzwa3 : Nat := 1
syntax zzwb3 := zzsm3
syntax "zzkw3 " zzwb3 : term
end Nw3
example (zzkw3 : Nat) : Nat := zzkw3
end
section
syntax zzwa4 := "zzinw4"
section
variable (zzwa4 : Nat)
syntax zzwb4 := "zzmid4 " zzwa4
end
syntax "zzkw4 " zzwb4 : term
example (zzkw4 : Nat) : Nat := zzkw4
end
section
syntax zzst1 := "zzinat1"
macro "zzmat1" : command => `(syntax "zzkat1 " zzst1 : term)
namespace Bt1
syntax zzst1 := "zzinbt1"
zzmat1
end Bt1
example : Nat := zzkat1 zzinat1
example : Nat := zzkat1 zzinbt1
end
section
macro (name := zzst2) "zzmat2" : command => `(syntax "zzkat2 " zzst2 : term)
namespace Bt2
syntax zzst2 := "zzinbt2"
zzmat2
end Bt2
example : Nat := zzkat2 zzmat2
example : Nat := zzkat2 zzinbt2
end
section
syntax zzst3 := "zzinat3"
macro "zzmat3" : command => `(syntax "zzkat3 " zzst3 : term)
namespace Bt3
syntax zzst3 := "zzinbt3"
end Bt3
open Bt3 in
zzmat3
example (zzkat3 : Nat) : Nat := zzkat3
end
section
syntax zzst4 := "zzinat4"
macro "zzmat4" : command => `(syntax "zzkat4 " zzst4 : term)
namespace Bt4
def zzst4 : Nat := 1
zzmat4
end Bt4
example (zzkat4 : Nat) : Nat := zzkat4
end
section
namespace At5
syntax zzst5 := "zzinat5"
macro "zzmat5" : command => `(syntax "zzkat5 " zzst5 : term)
end At5
namespace Bt5
syntax At5.zzst5 := "zzinbt5"
zzmat5
end Bt5
example : Nat := zzkat5 zzinat5
example : Nat := zzkat5 zzinbt5
end
section
syntax zzst6 := "zzinat6"
section
variable (zzst6 : Nat)
syntax "zzkat6 " zzst6 : term
end
example (zzkat6 : Nat) : Nat := zzkat6
end
section
syntax zzst7 := "zzinat7"
macro "zzmat7" : command => `(syntax "zzkat7 " zzst7 : term)
section
variable (zzst7 : Nat)
zzmat7
end
example (zzkat7 : Nat) : Nat := zzkat7
end
section
syntax zzst8 := "zzinat8"
namespace Bt8
syntax (name := zzst8) "zzkat8 " zzst8 : term
end Bt8
example (zzkat8 : Nat) : Nat := zzkat8
end
section
syntax Ct10.zzst10 := "zzinat10"
namespace Bt10
syntax (name := Ct10.zzst10) "zzkat10 " Ct10.zzst10 : term
end Bt10
example (zzkat10 : Nat) : Nat := zzkat10
end
section
namespace Nt13
syntax zzst13 := "zzinat13"
namespace Nt13
syntax zzst13 := "zzinbt13"
end Nt13
syntax "zzkat13 " Nt13.zzst13 : term
syntax "zzkbt13 " zzst13 : term
end Nt13
example : Nat := zzkbt13 zzinat13
example : Nat := zzkbt13 zzinbt13
end
section
macro (name := zzst21) "zzmat21 " n:ident : command => `(syntax (name := $n) "zzkat21 " zzst21 : term)
namespace Bt21
zzmat21 zzst21
end Bt21
example (zzkat21 : Nat) : Nat := zzkat21
end
section
macro (name := zzst22) "zzmat22" : command => `(syntax "zzkat22 " zzst22 : term)
namespace Bt22
def zzst22 : Nat := 1
zzmat22
end Bt22
example (zzkat22 : Nat) : Nat := zzkat22
end
section
macro (name := zzst23) "zzmat23" : command => `(syntax "zzkat23 " zzst23 : term)
section
variable (zzst23 : Nat)
zzmat23
end
example (zzkat23 : Nat) : Nat := zzkat23
end
section
macro (name := zzst24) "zzmat24" : command => `(syntax "zzkat24 " zzst24 : term)
namespace Bt24
syntax zzst24 := "zzinbt24"
end Bt24
open Bt24 in
zzmat24
example (zzkat24 : Nat) : Nat := zzkat24
end
section
macro (name := zzst25) "zzmat25" : command => `(syntax "zzkat25 " zzst25 : term)
namespace Bt25
zzmat25
end Bt25
example : Nat := zzkat25 zzmat25
example : Nat := zzkat25 zzinbt25
end
