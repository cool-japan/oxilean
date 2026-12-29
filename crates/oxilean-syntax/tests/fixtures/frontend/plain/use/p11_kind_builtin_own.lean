import Lean
namespace N
syntax (name := num) "zzk4 " term : term
macro_rules (kind := num) | `(zzk4 $x) => `($x)
example : Nat := zzk4 3
end N
syntax (name := hexnum) "zzk5 " term : term
macro_rules (kind := hexnum) | `(zzk5 $x) => `($x)
example : Nat := zzk5 3
example (zzk5 : Nat) : Nat := 0
macro (name := fieldIdx) "zzk6 " x:term : term => `($x)
example : Nat := zzk6 3
example (zzk6 : Nat) : Nat := 0
example (zzk7 : Nat) : Nat := zzk7
