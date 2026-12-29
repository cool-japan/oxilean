import Lean
namespace Nar4
def optional := id (Lean.Parser.symbol "zzvar4")
syntax "zzkar4 " optional : term in
syntax zzbar4 := "zziar4" in
#check 1
end Nar4
example (zzkar4 : Nat) : Nat := zzkar4
