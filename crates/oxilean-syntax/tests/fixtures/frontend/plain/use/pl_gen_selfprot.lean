-- Eighth run: the short name of a `protected` declaration is `M.P` (`mkDeclName`), so the parent
-- `P` is not the local of the structure being declared but the root `P`.
structure P where
  a : Nat
namespace M
protected structure P extends P where
  b : Nat
end M
syntax (name := M.P.other) "zzS0" : term
#guard_msgs (drop error) in
syntax (name := M.P.a) "zzS1" : term
example (zzS1 : Nat) : Nat := zzS1
