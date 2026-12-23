-- W11 S4v, seventh run (finding B1-F1 of the check of the sixth run, its two-module probe
-- b1mod, module A): a declaration Lean refuses under `#guard_msgs (drop error) in`. The file
-- reports no error, Lean writes its .olean, and `M.P` is NOT in Lean's environment of this
-- module; the port's summary, written from the text, holds it.
structure P where
  Glob : Nat
namespace M
def P.x : Nat := 1
#guard_msgs (drop error) in
structure P where
  x : Nat
end M
-- Controls (accepted): a constant and a structure the importers use.
def okA : Nat := 3
structure SB where
  b0 : Nat
