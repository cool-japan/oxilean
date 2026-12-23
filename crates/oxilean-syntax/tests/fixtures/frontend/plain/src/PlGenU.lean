-- No macro is in force at the `variable`; a local rule on a toolchain kind is at the definition.
structure S where
  a : Nat
section
variable (h : Fin (id 3))
macro "recu! " x:ident : term => `(let rec $x:ident : Nat → Nat := fun n => n; $x 1)
set_option hygiene false in
local macro_rules | `(id 3) => `(recu! S.go)
def dx (n : Nat) : Nat := n
end
