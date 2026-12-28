import Lean
open Lean Elab
syntax (name := zzKn) "zzkn" : command
def zzGn : Macro := fun _ => `(notation "zzoldn" => 0)
syntax (name := zzKt) "zzkt" : command
def zzGt : Macro := fun _ => `(notation "zzoldt" => 0)
syntax (name := zzKi) "zzki" : command
def zzGi : Macro := fun _ => `(notation "zzoldi" => 0)
syntax (name := zzKj) "zzkj" : command
def zzGj : Macro := fun _ => `(notation "zzoldj" => 0)
syntax (name := zzKe) "zzke" : command
syntax (name := X.simp) "zzat " ident : attr
syntax (name := Y.simp) "zzae " ident : attr
set_option quotPrecheck false in
set_option hygiene false in
notation "zzmkn" => (let rec @[zzat zzKn] zzF : Macro := zzGn; 1)
macro_rules (kind := X.simp) | `(attr| zzat $k) => `(attr| macro $k)
def zzuse4 : Nat := zzmkn
zzkn
example (zzoldn : Nat) : Nat := zzoldn
def zzE : Command.CommandElab := fun _ => do Command.elabCommand (← `(notation "zzolde" => 0))
macro "zzmke " k:ident : term => `(let rec @[zzae $k] zzF : Command.CommandElab := zzE; 1)
macro_rules (kind := Y.simp) | `(attr| zzae $k) => `(attr| command_elab $k)
def zzuse5 : Nat := zzmke zzKe
zzke
example (zzolde : Nat) : Nat := zzolde
macro "zzmkt" : term => `(let rec @[inline] zzF : Macro := zzGt; 1)
def zzd6 (_h : Nat := by exact (let rec @[noinline] zzF : Macro := zzGi; 1)) : Nat := 1
namespace Q
set_option hygiene false in
scoped macro_rules (kind := Lean.Parser.Attr.simple) | `(attr| irreducible) => `(attr| macro zzKj)
end Q
def zzuse8 : Nat := open Q in let rec @[irreducible] zzF : Macro := zzGj; 1
zzkj
example (zzoldj : Nat) : Nat := zzoldj
set_option hygiene false in
macro_rules (kind := Lean.Parser.Attr.simple) | `(attr| inline) => `(attr| macro zzKt)
def zzuse6 : Nat := zzmkt
zzkt
example (zzoldt : Nat) : Nat := zzoldt
set_option hygiene false in
macro_rules (kind := Lean.Parser.Attr.simple) | `(attr| noinline) => `(attr| macro zzKi)
def zzuse7 : Nat := zzd6
zzki
example (zzoldi : Nat) : Nat := zzoldi
