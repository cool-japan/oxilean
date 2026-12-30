import Lean
open Lean Parser
macro "zzccd6" : command => `(class AndThen (α : Type) where f : α → (Unit → α) → α)
namespace Ucd6
zzccd6
instance zzicd6 : AndThen Parser := ⟨fun p q => Lean.Parser.andthen p (Lean.Parser.andthen (symbol "zz1cd6") (q ()))⟩
end Ucd6
def zzpAcd6 : Parser := ident >> ident
syntax "fooAcd6 " zzpAcd6 : term
#check fooAcd6 abc xyz
attribute [-instance] Ucd6.zzicd6
