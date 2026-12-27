-- S4w part 3c (a form that was safe before): an earlier part adds a macro rule for the toolchain's kind `notation`;
-- the later part is a `notation`. Lean tries the newer rule first: `zzn` is no token.
macro_rules | `(notation "zzn" => 5) => `(def zzdummy := 1) in
notation "zzn" => 5
example (zzn : Nat) : Nat := zzn
