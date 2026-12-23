-- W11 S4v (entry 2, a site not under the rule yet: the class heads of `variable` and
-- `instance`, `frontend::driver::plain_checks`): inside `namespace S` the identifier `casesOn`
-- resolves to the generated `S.casesOn`, a constant the port's set does not hold.
-- Control: a class head that resolves to a toolchain class.
structure S where
  x : Nat
namespace S
variable [casesOn Nat]
#check (1 : Nat)
end S
section
variable [Inhabited Nat]
#check (2 : Nat)
end
