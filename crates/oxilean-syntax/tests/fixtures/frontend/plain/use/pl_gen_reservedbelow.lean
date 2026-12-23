-- Eighth run, finding A-N2: a reserved name below a generated one (`foo_ext_iff` of `@[ext]`).
-- Control: a reserved name below a realized reserved name registers (`Nat.pred.eq_1.congr_simp`).
structure S where
  x : Nat
@[ext] theorem foo_ext {a b : S} (h : a.x = b.x) : a = b := by
  cases a; cases b; cases h; rfl
syntax (name := foo_ext_iff.other) "zzI0" : term
#guard_msgs (drop error) in
syntax (name := foo_ext_iff.congr_simp) "zzI1" : term
example (zzI1 : Nat) : Nat := zzI1
