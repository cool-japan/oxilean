-- S4w part 3c: a list in a list: the later part is an element of an inner list.
macro "both! " a:command b:command : command => `($a:command $b:command)
macro "foo1" : command => `(notation "zzold" => 5)
both! macro_rules | `(foo1) => `(def zzdummy := 1) both! foo1 def zzother := 2
example (zzold : Nat) : Nat := zzold
