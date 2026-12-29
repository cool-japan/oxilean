import Lean
open Lean Parser
scoped syntax (name := X.d1) "zzb1" : term
scoped notation (name := X.d2) "zzb2" => 1
scoped syntax (name := d3) "zzb3" : term
@[scoped term_parser] def X.d4 : Parser := leading_parser "zzb4"
example (zzb1 : Nat) : Nat := zzb1
example (zzb2 : Nat) : Nat := zzb2
example (zzb3 : Nat) : Nat := zzb3
example (zzb4 : Nat) : Nat := zzb4
namespace N
scoped syntax (name := _root_.X.d5) "zzb5" : term
example (zzb5 : Nat) : Nat := 0
end N
example (zzb5 : Nat) : Nat := zzb5
section
open X
example (zzb1 : Nat) : Nat := 0
example (zzb2 : Nat) : Nat := 0
example (zzb3 : Nat) : Nat := zzb3
example (zzb4 : Nat) : Nat := 0
example (zzb5 : Nat) : Nat := zzb5
end
scoped syntax (name := _root_.X.d6) "zzb6" : term
example (zzb6 : Nat) : Nat := zzb6
