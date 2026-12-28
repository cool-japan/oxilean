import Lean
open Lean Elab
syntax (name := zzt2) "zzby " Lean.Parser.Term.doSeq : term
@[macro zzt2] def zzG2 : Macro := fun s => pure (Syntax.setKind s `Lean.byElab)
def zzuse2 : Nat := zzby do Lean.Parser.addToken "zzold2" .global; return Lean.mkNatLit 1
example (zzold2 : Nat) : Nat := zzold2
