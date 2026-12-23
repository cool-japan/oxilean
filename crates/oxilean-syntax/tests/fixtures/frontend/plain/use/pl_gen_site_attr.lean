-- W11 S4v (entry 2, a site not under the rule: attribute targets, `frontend::driver::effects`):
-- the target `instReprT` is the deriving's generated instance, a constant the port's set does
-- not hold. Control: a target the file declared.
structure T where
  x : Nat
deriving Repr
attribute [local instance] instReprT
#check (repr ({ x := 1 } : T))
def ctlT : Repr T := ⟨fun t _ => repr t.x⟩
attribute [local instance] ctlT
#check (repr ({ x := 2 } : T))
