import Lean
open Lean Parser
namespace Vcd4
abbrev Nat := AndThen Parser
macro "zzmkcd4" n:ident : command => `(variable ($n : Nat))
end Vcd4
zzmkcd4 zzicd4
def zzpAcd4 : Parser := ident >> ident
syntax "zzoldcd4 " zzpAcd4 : term
example (zzoldcd4 : Nat) : Nat := zzoldcd4
