import Lean
namespace Nar1
def optional := id (Lean.Parser.symbol "zzvar1")
syntax "zzkar1 " optional : term
end Nar1
example (zzkar1 : Nat) : Nat := zzkar1
