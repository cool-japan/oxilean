import Lean
open Lean Parser
namespace Vcd7
abbrev Nat := AndThen Parser
end Vcd7
open Vcd7 in
macro "zzmkcd7" n:ident : command => `(variable ($n : Vcd7.Nat))
zzmkcd7 zzicd7
def zzpAcd7 : Parser := ident >> ident
syntax "zzoldcd7 " zzpAcd7 : term
example (zzoldcd7 : Nat) : Nat := zzoldcd7
