import Lean
macro "zzmk " t:term : command => `(def _root_.zzN.zzr : Nat := $t)
zzmk 1
example : Nat := 0
