-- S4w part 3c: control of r3c_guard_three without the third part.
macro "both! " a:command b:command : command => `($a:command $b:command)
both! syntax "zzfoo" : term open Nonexistent
example (zzfoo : Nat) : Nat := zzfoo
