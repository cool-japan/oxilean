import Lean
namespace Nu17
def num := id (Lean.Parser.symbol "zzvu17")
syntax "zzku17 " num : term
end Nu17
example : Nat := zzku17 5
example : Nat := zzku17 zzvu17
