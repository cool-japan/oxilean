-- S4w part 3c: an earlier part adds `elab_rules` for a kind whose macro template the file holds. Lean tries the
-- macros before the elaborators (`elabCommand`), so the template still runs: `zzold` is a token.
import Lean
macro "foo1" : command => `(notation "zzold" => 5)
open Lean Elab Command in
elab_rules : command | `(foo1) => pure () in
foo1
example (zzold : Nat) : Nat := zzold
