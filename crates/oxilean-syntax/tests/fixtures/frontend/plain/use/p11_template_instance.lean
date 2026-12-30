import Lean
open Lean Parser
namespace Ucd5
class AndThen (α : Type) where
  f : α → (Unit → α) → α
end Ucd5
macro "zzmkcd5" : command => `(instance zzicd5 : AndThen Parser := ⟨fun p q => Lean.Parser.andthen p (Lean.Parser.andthen (symbol "zz1cd5") (q ()))⟩)
namespace Ucd5
zzmkcd5
end Ucd5
def zzpAcd5 : Parser := ident >> ident
syntax "fooAcd5 " zzpAcd5 : term
#check fooAcd5 abc xyz
attribute [-instance] Ucd5.zzicd5
