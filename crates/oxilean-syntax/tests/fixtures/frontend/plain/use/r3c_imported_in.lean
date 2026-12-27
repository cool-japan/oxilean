-- S4w part 3c (a form that was safe before): an earlier part adds a macro rule for a kind whose macro an import
-- (Init) holds; the later part is of that kind. Lean tries the newer rule first: `zznew` is a token.
macro_rules | `(declare_decidable_uint_quantifiers $t $b) => `(notation "zznew" => 5) in
declare_decidable_uint_quantifiers UInt8 8
example (zznew : Nat) : Nat := zznew
