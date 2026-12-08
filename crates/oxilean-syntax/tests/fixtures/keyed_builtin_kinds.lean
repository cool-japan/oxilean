import Lean
/-!
W9 instrument 2, K2 (`tests/keyed_kinds.rs`): the builtin node kinds of `Init/Prelude.lean`
(lines 5259-5328) and the pseudo-kind of `Syntax.missing` (`Syntax.getKind`, line 5354) that the
crate keys on by name. One line per constant: `<constant> <value>`.
-/
open Lean
#eval IO.println s!"choiceKind {choiceKind}"
#eval IO.println s!"nullKind {nullKind}"
#eval IO.println s!"groupKind {groupKind}"
#eval IO.println s!"identKind {identKind}"
#eval IO.println s!"strLitKind {strLitKind}"
#eval IO.println s!"charLitKind {charLitKind}"
#eval IO.println s!"numLitKind {numLitKind}"
#eval IO.println s!"hexnumKind {hexnumKind}"
#eval IO.println s!"scientificLitKind {scientificLitKind}"
#eval IO.println s!"nameLitKind {nameLitKind}"
#eval IO.println s!"fieldIdxKind {fieldIdxKind}"
#eval IO.println s!"hygieneInfoKind {hygieneInfoKind}"
#eval IO.println s!"interpolatedStrLitKind {interpolatedStrLitKind}"
#eval IO.println s!"interpolatedStrKind {interpolatedStrKind}"
#eval IO.println s!"Syntax.missing.getKind {Syntax.missing.getKind}"
