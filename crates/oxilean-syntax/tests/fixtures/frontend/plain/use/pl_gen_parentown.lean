-- W11 S4v, sixth run (finding F2, the control): the file's own parent `M.P` is the only
-- candidate of `extends P` at every stage of Lean's resolution, so the record of `M.R` is
-- still made: a name outside the flattened fields registers (an uppercase and a lowercase
-- one), the inherited field `M.R.Glob` is refused by Lean and in doubt in the port.
namespace M
structure P where
  Glob : Nat
structure R extends P where
  y : Nat
end M
syntax (name := M.R.Other) "zzR4" : term
#check (zzR4)
syntax (name := M.R.other_name) "zzR5" : term
#check (zzR5)
syntax (name := M.R.Glob) "zzR6" : term
#check (zzR6)
