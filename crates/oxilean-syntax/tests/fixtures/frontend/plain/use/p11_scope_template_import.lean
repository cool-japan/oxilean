import Lean
import B4M
open N.L1
open N.L2
open N.L3
open N.L4
open N.L5
open N.L7
open N.L9
open N.L7.S
example (zzl1 zzl2 : Nat) : Nat := zzl1
example (zzl3 : Nat) : Nat := 0
section
open X
example (zzrx : Nat) : Nat := 0
example (zznx zznxi : Nat) : Nat := zznx
end
example (zznx zznxi zzrx : Nat) : Nat := zznx
section
open N.X
example (zznx : Nat) : Nat := 0
example (zznxi : Nat) : Nat := 0
example (zzrx : Nat) : Nat := zzrx
end
namespace N
open X
example (zznx : Nat) : Nat := 0
example (zzrx : Nat) : Nat := 0
end N
open N
example (zzrx zznx : Nat) : Nat := zzrx
open X
example (zznxi : Nat) : Nat := 0
