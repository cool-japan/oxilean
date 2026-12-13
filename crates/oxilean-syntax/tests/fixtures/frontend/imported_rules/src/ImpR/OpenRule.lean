import Lean

-- A macro of an import for the toolchain kind `open` (finding B3 of the S4d review): Lean tries
-- it for every `open` it elaborates, nested ones included.
macro_rules
  | `(open $_x:ident) => `(#check 0)
