import Lean
namespace Au18
def zzxu18 := id (Lean.Parser.symbol "zzva18")
end Au18
namespace Bu18
def zzxu18 : Lean.Parser.Parser := Lean.Parser.symbol "zzvb18"
end Bu18
open Au18 Bu18 in
macro "zzku18 " zzxu18 : term => `(0)
example (zzku18 : Nat) : Nat := zzku18
