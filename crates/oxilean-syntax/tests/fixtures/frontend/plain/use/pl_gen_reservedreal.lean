/-! A reserved name below a reserved name that a proof REALIZED: once `Nat.pred.eq_1` is a
constant of the environment, `Nat.pred.eq_1.congr_simp` is reserved. Whether Lean sees the
realized constant at the `syntax` depends on `Elab.async`: on the command line (default `true`)
it does not, the name registers and `zzR` is a token (the message below); with
`Elab.async false`, as `goldparse` runs, Lean refuses the declaration. Neither the option's
default of the caller nor the realization is a fact of the text: a named gap. The twin without
the proof is `pl_gen_reservedtwice`. -/

theorem T.a : Nat.pred 0 = 0 := by rw [Nat.pred.eq_1]

#guard_msgs (drop error) in
syntax (name := Nat.pred.eq_1.congr_simp) "zzR" : term

macro_rules | `(zzR) => `(1)
#eval zzR
#check (zzR)
