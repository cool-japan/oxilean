-- Macro scope numbers under `… in` (expandInCmd: section, the command, end_local_scope, the
-- command, end): Lean's `_hyg.11` for a nested use, `_hyg.9` for a direct one.
macro "inner_b" : command => `(syntax (name := kkb) "tokb" : term)
macro "outer_b" : command => `(inner_b)
macro "single_c" : command => `(syntax (name := kkc) "tokc" : term)
macro "single_d" : command => `(syntax (name := kkd) "tokd" : term)
macro "inner_f" : command => `(syntax (name := kkf) "tokf" : term)
macro "outer_f" : command => `(inner_f)
open Nat in outer_b
set_option pp.all true in single_c
namespace Q
open Nat in open Nat in single_d
end Q
section S
set_option pp.all true in open Nat in outer_f
end S
#check tokb
#check tokc
#check tokd
#check tokf
