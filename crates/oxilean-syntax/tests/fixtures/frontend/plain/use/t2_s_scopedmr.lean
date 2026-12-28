import Lean
open Lean
namespace ZzN
scoped macro_rules (kind := Lean.Parser.Command.mutual) | _ => `(notation "zzold" => 5)
end ZzN
section
open ZzN
end
mutual
open ZzN
def zza : Nat := 1
end
example (zzold : Nat) : Nat := zzold
