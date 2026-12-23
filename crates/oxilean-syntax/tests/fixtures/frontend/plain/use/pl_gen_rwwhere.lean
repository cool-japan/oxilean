-- The same below a `private` definition and below a `where` function (`wh.goQ.goR`).
macro "recm! " x:ident : term => `(let rec $x:ident : Nat → Nat := fun n => n; $x 1)
def wh : Nat := goQ 1
  where goQ : Nat → Nat := fun _ => recm! goR
def wc : Nat := goQ 1
  where goQ : Nat → Nat := fun _ => 1
syntax (name := wc.goR) "zzC" : term
macro_rules | `(zzC) => `(3)
example : Nat := zzC
#guard_msgs (drop error) in
syntax (name := wh.goQ.goR) "zz1" : term
example (zz1 : Nat) : Nat := zz1
#check @wh.goQ.goR
