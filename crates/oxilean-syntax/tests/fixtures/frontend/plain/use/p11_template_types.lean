import Lean
section
open Lean Parser
macro "zzxce1" n:num : command => `(syntax:$n "zzoldce1" : term)
zzxce1 60
example (zzoldce1 : Nat) : Nat := zzoldce1
end
section
open Lean Parser
macro "zzxce2" t:ident : command => `(def zzdce2 : Nat := $t)
zzxce2 Nat.zero
example : zzdce2 = 0 := rfl
end
section
open Lean Parser
macro "zzxce3" ts:ident* : command => `(variable ($ts* : Nat))
zzxce3 zzace3 zzbce3
example : Nat := zzace3 + zzbce3
end
section
open Lean Parser
namespace ZzNce4
scoped syntax "zzoldce4" : term
end ZzNce4
macro "zzxce4 " xs:ident* : command => `(open $xs*)
zzxce4 ZzNce4
example (zzoldce4 : Nat) : Nat := zzoldce4
end
section
open Lean Parser
macro "zzxce5 " n:ident xs:ident,* : command => `(def $n : List Nat := [$xs,*])
zzxce5 zzdce5 Nat.zero, Nat.zero
example : zzdce5 = [0, 0] := rfl
end
section
open Lean
macro "zzxce6 " t:ident : command => `(syntax (name := $(mkIdent t.getId)) "zzoldce6" : term)
zzxce6 zzk
example (zzoldce6 : Nat) : Nat := zzoldce6
end
section
open Lean Parser
macro "zzxce7 " n:ident t:ident : command => `(def $n : Name := $(quote t.getId))
zzxce7 zzdce7 zzk
example : zzdce7 = `zzk := rfl
end
section
open Lean Parser
macro "zzxce8 " : command => `(syntax $(quote "zzoldce8"):str : term)
zzxce8
example (zzoldce8 : Nat) : Nat := zzoldce8
end
section
open Lean Parser
macro "zzxce9 " : command => `(syntax:$(quote 60) "zzoldce9" : term)
zzxce9
example (zzoldce9 : Nat) : Nat := zzoldce9
end
section
open Lean Parser
macro "zzxce10 " s:Lean.Parser.strLit : command => `(syntax $s:str : term)
zzxce10 "zzoldce10"
example (zzoldce10 : Nat) : Nat := zzoldce10
end
section
open Lean Parser
macro "zzxce11" x:(ppSpace ident) : command => `(def $x : Nat := 1)
zzxce11 zzdce11
example : zzdce11 = 1 := rfl
end
section
open Lean
macro "zzxce12 " t:ident : command => `(def $(mkIdent (t.getId ++ `b)) : Nat := 1)
zzxce12 zzkce12
example : zzkce12.b = 1 := rfl
end
section
open Lean
macro "zzxce13 " t:ident : command => `(syntax (name := zzk) "zzoldce13" : term
  theorem zztce13 (h : ∃ x : Nat, x = x) : True := by obtain ⟨$t, _⟩ := h; trivial)
zzxce13 y
example (zzoldce13 : Nat) : Nat := zzoldce13
end
section
open Lean Lean.TSyntax.Compat in
macro "zzxce14" t:term : command => `(syntax (name := $t) "zzoldce14" : term)
zzxce14 zzkkce14
example (zzoldce14 : Nat) : Nat := zzoldce14
end
section
open Lean Parser
macro "zzxce15" a:attr : command => `(@[$a] syntax "zzoldce15" : term)
zzxce15 inherit_doc
example (zzoldce15 : Nat) : Nat := zzoldce15
end
section
open Lean Parser
macro "zzxce16" t:term : command => `(syntax (name := $t) "zzoldce16" : term)
zzxce16 zzkkce16
example (zzoldce16 : Nat) : Nat := zzoldce16
end
section
open Lean Parser
namespace ZzNce17
scoped syntax "zzoldce17" : term
end ZzNce17
macro "zzxce17 " xs:term* : command => `(open $xs*)
zzxce17 ZzNce17
example (zzoldce17 : Nat) : Nat := zzoldce17
end
section
open Lean Parser
def zzfce18 := 1
macro "zzxce18 " xs:attr,* : command => `(attribute [$xs,*] zzfce18)
zzxce18 simp, inline
end
section
open Lean
macro "zzxce19 " t:term : command => `(syntax (name := $(mkIdent t.getId)) "zzoldce19" : term)
zzxce19 zzk
example (zzoldce19 : Nat) : Nat := zzoldce19
end
section
open Lean
macro "zzxce20 " : command => `(syntax $(mkIdent `zzoldce20):str : term)
zzxce20
example (zzoldce20 : Nat) : Nat := zzoldce20
end
section
open Lean Parser
macro "zzxce21 " t:ident : command => `(syntax (name := $(quote t.getId)) "zzoldce21" : term)
zzxce21 zzk
example (zzoldce21 : Nat) : Nat := zzoldce21
end
section
open Lean Parser
macro "zzxce22 " n:Lean.Parser.numLit : command => `(syntax:$n "zzoldce22" : term)
zzxce22 60
example (zzoldce22 : Nat) : Nat := zzoldce22
end
section
open Lean Parser
namespace ZzNce23
scoped syntax "zzoldce23" : term
end ZzNce23
macro "zzxce23 " x:(ident ident) : command => `(open $x)
zzxce23 ZzNce23 ZzNce23
example (zzoldce23 : Nat) : Nat := zzoldce23
end
section
open Lean Parser
macro "zzxce24 " x:"zztok" : command => `(syntax (name := $x) "zzoldce24" : term)
zzxce24 zztok
example (zzoldce24 : Nat) : Nat := zzoldce24
end
section
open Lean Parser
macro "zzxce25 " x:interpolatedStr(term) : command => `(syntax (name := zzk) "zzoldce25" : term
  def zzdce25 := $x)
zzxce25 "a"
example (zzoldce25 : Nat) : Nat := zzoldce25
end
section
open Lean Parser
macro "zzxce26 " x:(ident)? : command => `(syntax (name := $x) "zzoldce26" : term)
zzxce26 zzk
example (zzoldce26 : Nat) : Nat := zzoldce26
end
section
open Lean Parser
macro "zzxce27 " xs:ident : command => `(syntax (name := zzk) "zzoldce27" : term
  open $xs*)
zzxce27 Nat
example (zzoldce27 : Nat) : Nat := zzoldce27
end
section
open Lean Parser
namespace ZzNce28
scoped syntax "zzoldce28" : term
end ZzNce28
macro "zzxce28 " xs:ident,* : command => `(open $xs*)
zzxce28 ZzNce28
example (zzoldce28 : Nat) : Nat := zzoldce28
end
section
open Lean Parser
macro "zzxce29 " n:ident xs:term:max* : command => `(def $n : List Nat := [$xs,*])
zzxce29 zzdce29 1 2
example : zzdce29 = [1, 2] := rfl
end
