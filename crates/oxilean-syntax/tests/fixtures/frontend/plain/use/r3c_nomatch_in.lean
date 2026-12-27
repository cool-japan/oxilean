-- S4w part 3c: the newer rule of an earlier part does not match the later part's tree: Lean falls through to the
-- older rule (the template): `zzold` is a token.
macro "foo1 " n:num : command => `(notation "zzold" => $n)
macro_rules | `(foo1 2) => `(def zzdummy := 1) in
foo1 1
example (zzold : Nat) : Nat := zzold
