module
-- A-M1: the rule is global, in a module the exporter imports privately: not loaded here.
import PlGenS
public structure C0 extends Prod Nat Nat where
  y : Nat
syntax (name := C0.toRaw) "zzC" : term
macro_rules | `(zzC) => `(3)
example : Nat := zzC
#guard_msgs (drop error) in
syntax (name := S.toRaw) "zz1" : term
example (zz1 : Nat) : Nat := zz1
#check @S.toRaw
