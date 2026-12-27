-- S4w part 3c (the landed guard's flag): three parts: a handler's constant enters at the first (`termZzfoo`), the
-- tracker refuses the second, the third is a declaration (its handler hands a constant the text names).
macro "both3! " a:command b:command c:command : command => `($a:command $b:command $c:command)
both3! syntax "zzfoo" : term open Nonexistent def zzd := 1
example (zzfoo : Nat) : Nat := zzfoo
