import Lean
section
open Lean Parser
@[term_parser] def zzru1.{u} : Parser := leading_parser "zzkru1 " >> ident
end
example (zzkru1 : Nat) : Nat := zzkru1
section
open Lean Parser
def zzru2.alts.{u} : Parser := symbol "zziru2"
@[term_parser] def zzru2 : Parser := leading_parser "zzkru2 " >> zzru2.alts
end
example (zzkru2 : Nat) : Nat := zzkru2
section
open Lean Parser
@[term_parser] def zzru3.{u, u} : Parser := leading_parser "zzkru3 " >> ident
end
example (zzkru3 : Nat) : Nat := zzkru3
section
open Lean Parser
section
universe u v
def zzru4.{v} (α : Type v) : Type v := α
end
syntax (name := zzru4) "zzkru4" : term
end
example (zzkru4 : Nat) : Nat := zzkru4
section
open Lean Parser
universe u
def zzru20.alts.{u} : Parser := symbol "zziru20"
@[term_parser] def zzru20 : Parser := leading_parser "zzkru20 " >> zzru20.alts
end
example (zzkru20 : Nat) : Nat := zzkru20
section
open Lean Parser
def zzru5.{u} (u : Nat) : Nat := u
syntax (name := zzru5) "zzkru5" : term
end
example (zzkru5 : Nat) : Nat := zzkru5
section
open Lean Parser
theorem zzru6.{u} : True := (fun _ : Type u => trivial) PUnit
syntax (name := zzru6) "zzkru6" : term
end
example (zzkru6 : Nat) : Nat := zzkru6
section
open Lean Parser
set_option Elab.async false
theorem zzru18.{u} : True := trivial
syntax (name := zzru18) "zzkru18" : term
end
example (zzkru18 : Nat) : Nat := zzkru18
section
open Lean Parser
def zzru19.{u} (n : Nat) : Nat := (n : (fun _ : Type u → Nat => Nat) (fun _ => 0))
syntax (name := zzru19) "zzkru19" : term
end
example (zzkru19 : Nat) : Nat := zzkru19
section
open Lean Parser
structure zzru7.{u} where a : Nat
syntax (name := zzru7) "zzkru7" : term
end
example (zzkru7 : Nat) : Nat := zzkru7
section
open Lean Parser
inductive zzru8.{u} | a
syntax (name := zzru8) "zzkru8" : term
end
example (zzkru8 : Nat) : Nat := zzkru8
section
open Lean Parser
axiom zzru9.{u} : Nat
syntax (name := zzru9) "zzkru9" : term
end
example (zzkru9 : Nat) : Nat := zzkru9
section
open Lean Parser
instance zzru10.{u} : Inhabited Nat := ⟨1⟩
syntax (name := zzru10) "zzkru10" : term
end
example (zzkru10 : Nat) : Nat := zzkru10
section
open Lean Parser
opaque zzru11.{u} : Nat
syntax (name := zzru11) "zzkru11" : term
end
example (zzkru11 : Nat) : Nat := zzkru11
section
open Lean Parser
mutual
def zzru12.{u} : Nat := 1
def zzrv12.{u} : Nat := 1
end
syntax (name := zzru12) "zzkru12" : term
end
example (zzkru12 : Nat) : Nat := zzkru12
section
open Lean Parser
macro "zztru13(" l:level ")" : term => `(Type $l)
def zzru13.{u} (α : zztru13(u)) : zztru13(u) := α
syntax (name := zzru13) "zzkru13" : term
end
example (zzkru13 : Nat) : Nat := zzkru13
section
open Lean Parser
mutual
def zzru14.{u} (α : Type u) : Type u := α
def zzrv14.{u} : Nat := 1
end
syntax (name := zzrv14) "zzkru14" : term
end
example (zzkru14 : Nat) : Nat := zzkru14
section
open Lean Parser
def zzru15.{u, v, w, x} (α : Type (max u v)) (β : Sort w) : PUnit.{x + 1} := ⟨⟩
syntax (name := zzru15) "zzkru15" : term
end
example (zzkru15 : Nat) : Nat := zzkru15
section
open Lean Parser
section
universe u
end
def zzru16.{u} (α : Type u) : Type u := α
syntax (name := zzru16) "zzkru16" : term
end
example (zzkru16 : Nat) : Nat := zzkru16
section
open Lean Parser
theorem zzru17.{u} (α : Type u) (a : α) : a = a := rfl
syntax (name := zzru17) "zzkru17" : term
end
example (zzkru17 : Nat) : Nat := zzkru17
