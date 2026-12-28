import Lean
open Lean Elab
structure S where
  a : Nat
syntax (name := S.other) "zzC" : term
macro_rules | `(zzC) => `(3)
example : Nat := zzC
syntax (name := zzT) "mkh! " : term
syntax (name := X.simp) "zzat " ident : attr
def zzG : Macro := fun _ =>
  `(let rec $(mkIdent `S.go):ident : Nat → Nat := fun n => n; $(mkIdent `S.go) 1)
macro "zzmk " k:ident : term => `(let rec @[zzat $k] zzF : Macro := zzG; 1)
macro_rules (kind := X.simp) | `(attr| zzat $k) => `(attr| macro $k)
def zzuse : Nat := zzmk zzT
variable (h : Fin mkh!)
def dx (n : Nat) : Nat := n
#guard_msgs (drop error) in
syntax (name := S.go) "zz1" : term
example (zz1 : Nat) : Nat := zz1
