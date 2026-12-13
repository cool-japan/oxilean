-- A nested template whose expansion declares a `local notation` and a `local syntax`: the kinds
-- are private names (`mkPrivateName`, `elabSyntax`), `addMacroScopeIfLocal` is not called in
-- Lean 4.37, so no scope number reaches them; a `syntax (name := k)` beside them does.
macro "inner_z" : command => `(local notation "tokz" => (5 : Nat)
local syntax "toky" : term
syntax (name := kkz) "tokx" : term)
macro "outer_z" : command => `(inner_z)
section
outer_z
#check tokz
#check_failure toky
#check_failure tokx
end
