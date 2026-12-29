import Lean
namespace Nar5
def optional := id (Lean.Parser.symbol "zzvar5")
syntax "zzkar5 " optional : term in
#check 1
end Nar5
example (zzkar5 : Nat) : Nat := zzkar5
