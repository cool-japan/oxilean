-- S4w part 3c: as r3c_not_in, in a macro's list.
macro "both! " a:command b:command : command => `($a:command $b:command)
macro "foo1" : command => `(notation "zzold" => 5)
both! macro_rules | `(foo1) => `(def zzdummy := 1) foo1
example (zzold : Nat) : Nat := zzold
