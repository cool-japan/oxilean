-- S4w part 3c: the rule as a command of its own (two commands): the later command by the newer rule.
macro "foo1" : command => `(notation "zzold" => 5)
macro_rules | `(foo1) => `(def zzdummy := 1)
foo1
example (zzold : Nat) : Nat := zzold
