import Batteries.Tactic.Alias

-- A newer module's macro for the kind (as Mathlib's `Notation3` adds an arm to `scoped[NS]`):
-- Lean tries it before the declaring module's elaborator.
macro_rules
  | `(alias $a:ident := $_b:ident) => `(namespace $a)
