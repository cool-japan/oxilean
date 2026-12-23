-- W11 S4v (reviewer A, Q4): realizing a reserved name registers no namespace: after
-- `Nat.min.eq_def` is realized, `open Nat.min in` is still an unknown namespace.
#check @Nat.min.eq_def
open Nat.min in
#check 1
#check 2
