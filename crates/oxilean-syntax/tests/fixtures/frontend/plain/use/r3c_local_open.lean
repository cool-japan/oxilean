-- S4w part 3c: the same with the section still open at the later part: the local rule is in force, the later part
-- is a definition, `zzold` is no token.
macro "both4! " a:command b:command c:command d:command : command => `($a:command $b:command $c:command $d:command)
macro "foo1" : command => `(notation "zzold" => 5)
both4! section local macro_rules | `(foo1) => `(def zzdummy := 1) foo1 end
example (zzold : Nat) : Nat := zzold
