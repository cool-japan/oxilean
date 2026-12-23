structure Nat.pred.freeName where
  c : Nat

syntax (name := Nat.pred.freeName.c) "tokEf" : term

structure Nat.pred.eq_def where
  c : Nat

syntax (name := Nat.pred.eq_def.c) "tokEc" : term

#check tokEc
