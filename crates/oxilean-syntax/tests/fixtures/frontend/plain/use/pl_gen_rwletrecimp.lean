-- A-M2 seen by an importer.
import PlGenH
syntax (name := g0.go) "zzC" : term
macro_rules | `(zzC) => `(3)
example : Nat := zzC
#guard_msgs (drop error) in
syntax (name := f.go) "zz1" : term
example (zz1 : Nat) : Nat := zz1
#guard_msgs (drop error) in
syntax (name := F.Go) "zz2" : term
example (zz2 : Nat) : Nat := zz2
#check @f.go
