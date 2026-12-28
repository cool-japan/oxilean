import Lean
open Lean Elab Doc
syntax (name := X.doc_role) "zzat" : term
declare_syntax_cat zzcat
syntax (name := zzI) Lean.Parser.Term.attrKind term : zzcat
syntax (name := zzL) "zzl" "[" (zzcat <|> Lean.Parser.Term.attrInstance),* "]" ident : term
def zzE : TSyntaxArray `Lean.Doc.Parser.inline → DocM (Inline ElabInline) := fun _ => do
  Lean.Parser.addToken "zzold" .global
  return .empty
macro_rules | `(zzl [$xs:attrInstance,*] $f:ident) => `(let rec @[$xs,*] $f:ident : TSyntaxArray `Lean.Doc.Parser.inline → DocM (Inline ElabInline) := zzE; 1)
def zzuse : Nat := zzl [zzat] zzF
set_option doc.verso true
/-- {zzuse.zzF}`x` -/
def dx : Nat := 1
example (zzold : Nat) : Nat := zzold
