import Lean
open Lean Parser
def zzqcb14 : MacroM Lean.Term := `(term| $(let rec @[instance] zzicb14 : AndThen Parser := ⟨fun p q => Lean.Parser.andthen p (Lean.Parser.andthen (symbol "zz1cb14") (q ()))⟩; ⟨Syntax.missing⟩))
def zzpAcb14 : Parser := ident >> ident
syntax "fooAcb14 " zzpAcb14 : term
#check fooAcb14 abc xyz
attribute [-instance] zzqcb14.zzicb14
