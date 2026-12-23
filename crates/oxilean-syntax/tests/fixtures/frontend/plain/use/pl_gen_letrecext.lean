-- `@[ext]` on a `where` theorem of a definition declares `d.go_iff` (`realizeExtIffTheorem`,
-- `Lean/Elab/Tactic/Ext.lean`); without an attribute there is no such name.
structure S where
  x : Nat
def d : Nat := 1
where
  @[ext] go (a b : S) (h : a.x = b.x) : a = b := by
    cases a; cases b; cases h; rfl
def e : Nat := 1
where
  gu (a b : S) (h : a.x = b.x) : a = b := by
    cases a; cases b; cases h; rfl
syntax (name := e.gu_iff) "zzC" : term
macro_rules | `(zzC) => `(3)
example : Nat := zzC
#guard_msgs (drop error) in
syntax (name := d.go_iff) "zz1" : term
example (zz1 : Nat) : Nat := zz1
#check @d.go_iff
