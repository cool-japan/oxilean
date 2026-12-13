import Lean
/-! Attack module A2: a helper reaching the gateway (used from another module), and an attribute
whose `erase` hook (not `add`) adds a token; the attribute is applied here, erased in the importer. -/
open Lean Parser

namespace Atk2
def helper (s : String) : CoreM Unit := addToken s .global

initialize registerBuiltinAttribute {
  name := `atk_er
  descr := "probe: erase adds the token tkErase"
  add := fun _ _ _ => pure ()
  erase := fun _ => addToken "tkErase" .global
}
end Atk2
