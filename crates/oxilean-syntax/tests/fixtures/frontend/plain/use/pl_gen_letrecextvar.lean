-- The same in a binder of a `variable` command: `goX_iff` is a root constant.
structure S where
  x : Nat
section
variable (k : Fin (let rec @[ext] goX (a b : S) (h : a.x = b.x) : a = b := by
    { cases a; cases b; cases h; rfl }; 1))
def dk : Nat := k.val
end
syntax (name := goX_ifg) "zzC" : term
macro_rules | `(zzC) => `(3)
example : Nat := zzC
#guard_msgs (drop error) in
syntax (name := goX_iff) "zz1" : term
example (zz1 : Nat) : Nat := zz1
#check @goX_iff
