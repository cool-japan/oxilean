-- A `let rec` a template writes without hygiene, used in a binder of a `variable` command: `goH`.
syntax (name := goFree) "zzC" : term
macro_rules | `(zzC) => `(3)
example : Nat := zzC
set_option hygiene false in
macro "mkq! " : term => `(let rec goH : Nat → Nat := fun n => n; goH 1)
variable (h : Fin mkq!)
def dx (n : Nat) : Nat := n
#guard_msgs (drop error) in
syntax (name := goH) "zz1" : term
example (zz1 : Nat) : Nat := zz1
#check @goH
