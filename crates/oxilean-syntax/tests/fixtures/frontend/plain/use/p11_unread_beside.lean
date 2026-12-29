import Lean
namespace Au6
def zzxu6 := id (Lean.Parser.symbol "zzva6")
end Au6
namespace Bu6
def zzxu6 : Lean.Parser.Parser := Lean.Parser.symbol "zzvb6"
end Bu6
open Au6 Bu6 in
syntax "zzku6 " zzxu6 : term
example (zzku6 : Nat) : Nat := zzku6
