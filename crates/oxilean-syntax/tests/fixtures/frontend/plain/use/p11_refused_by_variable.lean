import Lean
section
open Lean Parser
variable {β : Type u}
def zzrv1.{u} (α : Type u) : Type u := α
syntax (name := zzrv1) "zzkrv1" : term
end
example (zzkrv1 : Nat) : Nat := zzkrv1
section
open Lean Parser
variable {β : Type u}
theorem zzrv2.{u} (α : Type u) (a : α) : a = a := rfl
syntax (name := zzrv2) "zzkrv2" : term
end
example (zzkrv2 : Nat) : Nat := zzkrv2
section
open Lean Parser
variable {β : Type u}
instance zzrv3.{u} (α : Type u) : Inhabited (Option α) := ⟨none⟩
syntax (name := zzrv3) "zzkrv3" : term
end
example (zzkrv3 : Nat) : Nat := zzkrv3
section
open Lean Parser
variable {β : Type u}
structure zzrv4.{u} (α : Type u) where a : α
syntax (name := zzrv4) "zzkrv4" : term
end
example (zzkrv4 : Nat) : Nat := zzkrv4
section
open Lean Parser
variable {β : Type u}
inductive zzrv5.{u} (α : Type u) | a (x : α)
syntax (name := zzrv5) "zzkrv5" : term
end
example (zzkrv5 : Nat) : Nat := zzkrv5
section
open Lean Parser
variable {β : Type u}
class zzrv6.{u} (α : Type u) where a : α
syntax (name := zzrv6) "zzkrv6" : term
end
example (zzkrv6 : Nat) : Nat := zzkrv6
section
open Lean Parser
variable {β : Type u}
axiom zzrv7.{u} (α : Type u) : Nonempty (Option α)
syntax (name := zzrv7) "zzkrv7" : term
end
example (zzkrv7 : Nat) : Nat := zzkrv7
section
open Lean Parser
variable {β : Type u}
opaque zzrv8.{u} (α : Type u) : Option α
syntax (name := zzrv8) "zzkrv8" : term
end
example (zzkrv8 : Nat) : Nat := zzkrv8
section
open Lean Parser
variable {β : Type u}
abbrev zzrv9.{u} (α : Type u) : Type u := α
syntax (name := zzrv9) "zzkrv9" : term
end
example (zzkrv9 : Nat) : Nat := zzkrv9
section
open Lean Parser
variable {β : Type u}
mutual
inductive zzrv10.{u} (α : Type u) | a (x : α)
inductive zzobrv10.{u} (α : Type u) | b (x : α)
end
syntax (name := zzrv10) "zzkrv10" : term
end
example (zzkrv10 : Nat) : Nat := zzkrv10
section
open Lean Parser
variable {β : Type u}
namespace Qrv11
def _root_.zzrv11.{u} (α : Type u) : Type u := α
end Qrv11
syntax (name := zzrv11) "zzkrv11" : term
end
example (zzkrv11 : Nat) : Nat := zzkrv11
section
open Lean Parser
variable (x : Sort u)
def zzrv12.{u} (α : Type u) : Type u := α
syntax (name := zzrv12) "zzkrv12" : term
end
example (zzkrv12 : Nat) : Nat := zzkrv12
section
open Lean Parser
variable (x : PUnit.{u})
def zzrv13.{u} (α : Type u) : Type u := α
syntax (name := zzrv13) "zzkrv13" : term
end
example (zzkrv13 : Nat) : Nat := zzkrv13
section
open Lean Parser
variable {β : Type (u+1)} {γ : Sort (imax v w)}
def zzrv14.{w} (α : Type w) : Type w := α
syntax (name := zzrv14) "zzkrv14" : term
end
example (zzkrv14 : Nat) : Nat := zzkrv14
section
open Lean Parser
variable [Inhabited (Type u)]
def zzrv15.{u} (α : Type u) : Type u := α
syntax (name := zzrv15) "zzkrv15" : term
end
example (zzkrv15 : Nat) : Nat := zzkrv15
section
open Lean Parser
variable (x : (PUnit : Type u))
def zzrv16.{u} (α : Type u) : Type u := α
syntax (name := zzrv16) "zzkrv16" : term
end
example (zzkrv16 : Nat) : Nat := zzkrv16
section
open Lean Parser
variable (x : Nat := (fun _ : Type u => 0) PUnit)
def zzrv17.{u} (α : Type u) : Type u := α
syntax (name := zzrv17) "zzkrv17" : term
end
example (zzkrv17 : Nat) : Nat := zzkrv17
section
open Lean Parser
variable (f : (α : Type u) → α → α) (y : ∀ (α : Type w), α → α)
def zzrv18.{w} (α : Type w) : Type w := α
syntax (name := zzrv18) "zzkrv18" : term
end
example (zzkrv18 : Nat) : Nat := zzkrv18
section
open Lean Parser
variable {β : Type u}
section
def zzrv19.{u} (α : Type u) : Type u := α
end
syntax (name := zzrv19) "zzkrv19" : term
end
example (zzkrv19 : Nat) : Nat := zzkrv19
section
open Lean Parser
variable {β : Type u} in
def zzrv20.{u} (α : Type u) : Type u := α
syntax (name := zzrv20) "zzkrv20" : term
end
example (zzkrv20 : Nat) : Nat := zzkrv20
section
open Lean Parser
variable {β : Type u}
variable (β)
def zzrv21.{u} (α : Type u) : Type u := α
syntax (name := zzrv21) "zzkrv21" : term
end
example (zzkrv21 : Nat) : Nat := zzkrv21
section
open Lean Parser
set_option autoImplicit false
variable {β : Type u}
set_option autoImplicit true
def zzrv22.{u} (α : Type u) : Type u := α
syntax (name := zzrv22) "zzkrv22" : term
end
example (zzkrv22 : Nat) : Nat := zzkrv22
section
open Lean Parser
variable {β : Type u₁}
set_option relaxedAutoImplicit false
def zzrv23.{u₁} (α : Type u₁) : Type u₁ := α
syntax (name := zzrv23) "zzkrv23" : term
end
example (zzkrv23 : Nat) : Nat := zzkrv23
section
open Lean Parser
set_option relaxedAutoImplicit false
variable (x : set_option relaxedAutoImplicit true in PUnit.{uu})
def zzrv24.{uu} (α : Type uu) : Type uu := α
syntax (name := zzrv24) "zzkrv24" : term
end
example (zzkrv24 : Nat) : Nat := zzkrv24
section
open Lean Parser
macro "zzvrv25 " l:ident : command => `(variable {β : Type $l})
zzvrv25 u
def zzrv25.{u} (α : Type u) : Type u := α
syntax (name := zzrv25) "zzkrv25" : term
end
example (zzkrv25 : Nat) : Nat := zzkrv25
section
open Lean Parser
macro "zztrv26 " l:level : term => `(Type $l)
variable (x : zztrv26 u)
def zzrv26.{u} (α : Type u) : Type u := α
syntax (name := zzrv26) "zzkrv26" : term
end
example (zzkrv26 : Nat) : Nat := zzkrv26
section
open Lean Parser
macro "zztdrv27 " l:term : term => `(List $l)
variable (x : zztdrv27 (Type u))
def zzrv27.{u} (α : Type u) : Type u := α
syntax (name := zzrv27) "zzkrv27" : term
end
example (zzkrv27 : Nat) : Nat := zzkrv27
section
open Lean Parser
variable (γ : List u)
macro_rules | `(List $x:ident) => `(Type $x:ident)
def zzrv28.{u} (α : Type u) : Type u := α
syntax (name := zzrv28) "zzkrv28" : term
end
example (zzkrv28 : Nat) : Nat := zzkrv28
section
open Lean Parser
set_option hygiene false in
macro "zztrv29" : term => `(Type u)
variable (x : zztrv29)
def zzrv29.{u} (α : Type u) : Type u := α
syntax (name := zzrv29) "zzkrv29" : term
end
example (zzkrv29 : Nat) : Nat := zzkrv29
section
open Lean Parser
set_option hygiene false in
notation "zzTrv30" => Type u
variable (x : zzTrv30)
def zzrv30.{u} (α : Type u) : Type u := α
syntax (name := zzrv30) "zzkrv30" : term
end
example (zzkrv30 : Nat) : Nat := zzkrv30
section
open Lean Parser
syntax "zztbrv31" : term
set_option hygiene false in
macro_rules | `(zztbrv31) => `(Type u)
variable (x : zztbrv31)
def zzrv31.{u} (α : Type u) : Type u := α
syntax (name := zzrv31) "zzkrv31" : term
end
example (zzkrv31 : Nat) : Nat := zzkrv31
section
open Lean Parser
macro "zztrv32 " l:ident : term => `(Nat)
variable (x : zztrv32 u)
def zzrv32.{u} (α : Type u) : Type u := α
syntax (name := zzrv32) "zzkrv32" : term
end
example (zzkrv32 : Nat) : Nat := zzkrv32
section
open Lean Parser
section
variable {β : Type u}
end
def zzrv33.{u} (α : Type u) : Type u := α
syntax (name := zzrv33) "zzkrv33" : term
end
example (zzkrv33 : Nat) : Nat := zzkrv33
section
open Lean Parser
variable {β : Type u} in
def zzovrv34 : Nat := 1
def zzrv34.{u} (α : Type u) : Type u := α
syntax (name := zzrv34) "zzkrv34" : term
end
example (zzkrv34 : Nat) : Nat := zzkrv34
section
open Lean Parser
variable {β : Type _} {γ : Type v}
def zzrv35.{u} (α : Type u) : Type u := α
syntax (name := zzrv35) "zzkrv35" : term
end
example (zzkrv35 : Nat) : Nat := zzkrv35
section
open Lean Parser
variable {u : Nat} (h : u = u)
def zzrv36.{u} (α : Type u) : Type u := α
syntax (name := zzrv36) "zzkrv36" : term
end
example (zzkrv36 : Nat) : Nat := zzkrv36
section
open Lean Parser
variable (h : Fin u)
def zzrv37.{u} (α : Type u) : Type u := α
syntax (name := zzrv37) "zzkrv37" : term
end
example (zzkrv37 : Nat) : Nat := zzkrv37
section
open Lean Parser
variable (x : Nat := by exact (fun _ : Type u => 0) PUnit)
def zzrv38.{u} (α : Type u) : Type u := α
syntax (name := zzrv38) "zzkrv38" : term
end
example (zzkrv38 : Nat) : Nat := zzkrv38
section
open Lean Parser
variable {β : Type u}
set_option autoImplicit false
def zzrv39.{u} (α : Type u) : Type u := α
syntax (name := zzrv39) "zzkrv39" : term
end
example (zzkrv39 : Nat) : Nat := zzkrv39
section
open Lean Parser
variable {β : Type u}
set_option autoImplicit false in
def zzrv40.{u} (α : Type u) : Type u := α
syntax (name := zzrv40) "zzkrv40" : term
end
example (zzkrv40 : Nat) : Nat := zzkrv40
section
open Lean Parser
variable {β : Type uu}
set_option relaxedAutoImplicit false
def zzrv41.{uu} (α : Type uu) : Type uu := α
syntax (name := zzrv41) "zzkrv41" : term
end
example (zzkrv41 : Nat) : Nat := zzkrv41
section
open Lean Parser
macro "zzvrv42" : command => `(variable {β : Type u})
zzvrv42
def zzrv42.{u} (α : Type u) : Type u := α
syntax (name := zzrv42) "zzkrv42" : term
end
example (zzkrv42 : Nat) : Nat := zzkrv42
section
open Lean Parser
macro "zztrv43" : term => `(Type u)
variable (x : zztrv43)
def zzrv43.{u} (α : Type u) : Type u := α
syntax (name := zzrv43) "zzkrv43" : term
end
example (zzkrv43 : Nat) : Nat := zzkrv43
section
open Lean Parser
variable {β : Type u}
def zzrv44 (α : Type u) : Type u := α
syntax (name := zzrv44) "zzkrv44" : term
end
example (zzkrv44 : Nat) : Nat := zzkrv44
section
open Lean Parser
elab "zztrv45" : term => do Elab.Term.levelMVarToParam (.sort (.succ (← Meta.mkFreshLevelMVar)))
variable {β : zztrv45}
def zzrv45.{u_1} (α : Type u_1) : Type u_1 := α
syntax (name := zzrv45) "zzkrv45" : term
end
example (zzkrv45 : Nat) : Nat := zzkrv45
section
open Lean Parser
set_option autoImplicit false
elab "zztbrv46" : term => do Elab.Term.levelMVarToParam (.sort (.succ (← Meta.mkFreshLevelMVar)))
variable {β : zztbrv46}
def zzrv46.{u_1} (α : Type u_1) : Type u_1 := α
syntax (name := zzrv46) "zzkrv46" : term
end
example (zzkrv46 : Nat) : Nat := zzkrv46
