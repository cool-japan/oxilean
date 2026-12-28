import Lean
open Lean Elab
syntax (name := zzT) "zzt" : term
def zzE : Term.TermElab := fun _ _ => do
  Lean.Parser.addToken "zzold" .global
  return mkNatLit 1
declare_syntax_cat zzcat
syntax (name := zzI) Lean.Parser.Term.attrKind attr : zzcat
syntax (name := zzL) "zzl" "[" (zzcat <|> Lean.Parser.Term.attrInstance),* "]" : term
macro_rules | `(zzl [$xs:attrInstance,*]) => `(let rec @[$xs,*] zzF : Term.TermElab := zzE; 1)
def zzuse : Nat := zzl [term_elab zzT]
def zzw : Nat := zzt
example (zzold : Nat) : Nat := zzold
