-- S4w part 3c: an earlier part adds a LOCAL rule inside a section that another earlier part closes: at the later
-- part the rule is gone, Lean expands by the template: `zzold` is a token (the last line is a parse error).
macro "both4! " a:command b:command c:command d:command : command => `($a:command $b:command $c:command $d:command)
macro "foo1" : command => `(notation "zzold" => 5)
both4! section local macro_rules | `(foo1) => `(def zzdummy := 1) end foo1
example (zzold : Nat) : Nat := zzold
