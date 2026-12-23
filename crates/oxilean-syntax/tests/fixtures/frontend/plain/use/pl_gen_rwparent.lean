-- A-M1: a LOCAL rule of the module rewrote the parent of `S` (`Foo Nat` to `Bar`): `Glob` is a field of `S`.
import PlGenH
syntax (name := C0.Glob) "zzC" : term
macro_rules | `(zzC) => `(3)
example : Nat := zzC
#guard_msgs (drop error) in
syntax (name := S.Glob) "zz1" : term
example (zz1 : Nat) : Nat := zz1
