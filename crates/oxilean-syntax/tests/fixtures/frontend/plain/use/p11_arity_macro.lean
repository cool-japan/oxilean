import Lean
namespace Nar3
def optional := id (Lean.Parser.symbol "zzvar3")
macro "zzkar3 " optional : term => `(0)
macro "zzcar3 " a:optional : term => `(0)
end Nar3
example (zzkar3 : Nat) : Nat := zzkar3
example (zzcar3 : Nat) : Nat := zzcar3
