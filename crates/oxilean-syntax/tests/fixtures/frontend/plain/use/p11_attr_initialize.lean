import Lean
open Lean Parser
@[instance] initialize zzicb9 : AndThen Parser ← pure ⟨fun p q => Lean.Parser.andthen p (Lean.Parser.andthen (symbol "zz1cb9") (q ()))⟩
def zzpAcb9 : Parser := ident >> ident
syntax "fooAcb9 " zzpAcb9 : term
example (fooAcb9 : Nat) : Nat := fooAcb9
