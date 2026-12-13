import Lean

-- A macro for a toolchain command kind: `elabCommand` tries it before the toolchain's elaborator.
macro_rules
  | `(#print "zzf") => `(notation "zzf" => (2 : Nat))
