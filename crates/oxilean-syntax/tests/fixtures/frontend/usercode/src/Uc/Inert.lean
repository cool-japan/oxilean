import Lean
/-! Step S4j: the decision's `use_attr` probe (D6.1) with an attribute whose `add` does nothing:
the user code runs where the attribute is applied, and changes nothing the parser reads. -/
open Lean

namespace Uc

initialize registerBuiltinAttribute {
  name := `uc_inert
  descr := "probe: an attribute whose add does nothing"
  add := fun _ _ _ => pure ()
}

end Uc
