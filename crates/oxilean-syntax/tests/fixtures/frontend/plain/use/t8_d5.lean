import Lean
open Lean
declare_syntax_cat zzcat
syntax (name := zzI) Lean.Parser.Term.attrKind attr : zzcat
syntax (name := zzL) "zzl" "[" (zzcat <|> Lean.Parser.Term.attrInstance),* "]" : term
macro_rules | `(zzl [$xs:attrInstance,*]) => `(let rec @[$xs,*] zzP : Lean.Parser.Parser := Lean.Parser.symbol "zzold"; 1)
def zzuse : Nat := zzl [term_parser]
example (zzold : Nat) : Nat := zzold
