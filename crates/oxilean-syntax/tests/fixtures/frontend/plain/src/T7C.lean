import Lean
open Lean Elab
macro "zzin" : attr => `(attr| inline)
syntax (name := zzT) "zzt" : term
namespace Q
scoped macro "zzno" : attr => `(attr| noinline)
end Q
