module
import Lean
import all KMf
section
namespace N
macro (name := X.c) "zzkKh" : command => `(notation "zztKh" => 0)
zzkKh
end N
example (zztKh : Nat) : Nat := zztKh
end
section
open Lean Parser in
@[command_parser] meta def zzpMe : Parser := node `zzkMe (symbol "zzoldMe")
scoped macro (name := zzkMe) "zznewMe" : command => `(notation "zztMe" => 0)
zzoldMe
example (zztMe : Nat) : Nat := zztMe
end
section
macro (name := zzsv5) "zzmv5" : command => `(variable (zzsv5 : Nat) in syntax "zzkv5 " zzsv5 : term)
zzmv5
example (zzkv5 : Nat) : Nat := zzkv5
end
syntax zzst9 := "zzinat9"
namespace Bt9
syntax zzst9 := "zzkat9 " zzst9
end Bt9
