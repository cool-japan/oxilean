import Uc.Inert
/-! Step S4j: D6.1's `use_attr` with an inert attribute (`add := fun _ _ _ => pure ()`). -/
def uctkAttr := 1
#check uctkAttr
@[uc_inert] def f := 1
-- the attribute's code ran and did nothing: the next command parses as before
#check uctkAttr
def g := f + uctkAttr
