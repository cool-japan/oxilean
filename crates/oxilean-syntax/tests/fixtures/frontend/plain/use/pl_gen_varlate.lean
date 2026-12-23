-- The rule that makes the `let rec` comes after the `variable` command: the next definition
-- elaborates the binders again and declares `S.go`.
structure S where
  a : Nat
syntax (name := S.other) "zzC" : term
macro_rules | `(zzC) => `(3)
example : Nat := zzC
syntax "mkv! " : term
macro_rules | `(mkv!) => `(3)
variable (h : Fin mkv!)
macro "recv! " x:ident : term => `(let rec $x:ident : Nat → Nat := fun n => n; $x 1)
set_option hygiene false in
macro_rules | `(mkv!) => `(recv! S.go)
def dx (n : Nat) : Nat := n
#guard_msgs (drop error) in
syntax (name := S.go) "zz1" : term
example (zz1 : Nat) : Nat := zz1
#check @S.go
