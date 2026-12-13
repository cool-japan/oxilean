-- W11 S4q (finding C1 of the check of S4o and S4p): the narrowing is decided in the file's import closure. `AndThen` is narrowed over the whole class table (`import Lean, Lake`), but no module of `closure(Init)` declares a toolchain instance of it (`Lean.Parser.instAndThenParser` and the others are outside `Init`): Lean answers a goal `AndThen ?m` with no candidate `.none` at once, and with `instance : AndThen U` stuck (postponed), so the instance stays foreign here (the wide side); Lean registers the later syntax
structure U where
  x : Nat
instance : AndThen U := ⟨fun a _ => a⟩
syntax "zzcl" : term
#check zzcl
