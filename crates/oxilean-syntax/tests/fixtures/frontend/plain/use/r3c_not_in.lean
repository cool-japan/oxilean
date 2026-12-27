-- S4w part 3c (entry S4w-41): an earlier part adds a NEWER macro rule for a kind whose macro template the file holds;
-- the later part is of that kind. Lean expands it by the newer rule (a definition): `zzold` is no token.
macro "foo1" : command => `(notation "zzold" => 5)
macro_rules | `(foo1) => `(def zzdummy := 1) in
foo1
example (zzold : Nat) : Nat := zzold
