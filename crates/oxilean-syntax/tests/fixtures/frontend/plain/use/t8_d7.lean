import Lean
open Lean Elab
structure S where
  a : Nat
syntax (name := S.other) "zzC" : term
macro_rules | `(zzC) => `(3)
example : Nat := zzC
syntax (name := zzT) "mkh! " : term
declare_syntax_cat zzcat
syntax (name := zzI) Lean.Parser.Term.attrKind attr : zzcat
syntax (name := zzL) "zzl" "[" (zzcat <|> Lean.Parser.Term.attrInstance),* "]" : term
def zzG : Macro := fun _ =>
  `(let rec $(mkIdent `S.go):ident : Nat → Nat := fun n => n; $(mkIdent `S.go) 1)
macro_rules | `(zzl [$xs:attrInstance,*]) => `(let rec @[$xs,*] zzF : Macro := zzG; 1)
def zzuse : Nat := zzl [macro zzT]
variable (h : Fin mkh!)
def dx (n : Nat) : Nat := n
#guard_msgs (drop error) in
syntax (name := S.go) "zz1" : term
example (zz1 : Nat) : Nat := zz1
