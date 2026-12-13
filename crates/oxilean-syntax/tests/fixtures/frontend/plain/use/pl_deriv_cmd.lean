-- W11 S4n entry 3 (finding C7): a file template rule on `mutual` rewrites what the toolchain `deriving` handler generates (probe DerivHijack2.lean of the S4m check).
import Lean
inductive Foo where | a | b
-- A user TEMPLATE macro rule for the toolchain kind `mutual`; the toolchain `deriving` command's
-- Repr handler elaborates a generated `mutual … end` block with `elabCommand`.
macro_rules | `(mutual $_ds* end) => `(syntax "tokDeriv" : term)
deriving instance Repr for Foo
#check tokDeriv
#check 1
