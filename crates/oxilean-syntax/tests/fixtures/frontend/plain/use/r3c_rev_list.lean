-- S4w part 3c: the order turned round: the first part is elaborated by the OLD rule (the template), the rule comes
-- after it: `zzold` is a token (the last line is a parse error).
macro "both! " a:command b:command : command => `($a:command $b:command)
macro "foo1" : command => `(notation "zzold" => 5)
both! foo1 macro_rules | `(foo1) => `(def zzdummy := 1)
example (zzold : Nat) : Nat := zzold
