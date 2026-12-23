-- Eighth run, entry (6): a `protected` structure of the toolchain behind an atomic identifier,
-- reached through an explicit open inside its own namespace (`Lean.Meta.Iterator`, field `next`).
import Lean
namespace Lean.Meta
open Lean.Meta (Iterator)
structure G1 extends Iterator Nat where
  g : Nat
end Lean.Meta
syntax (name := Lean.Meta.G1.other) "zzS0" : term
#guard_msgs (drop error) in
syntax (name := Lean.Meta.G1.next) "zzS1" : term
example (zzS1 : Nat) : Nat := zzS1
