-- Eighth run, finding B-F1 across modules: Lean refuses `structure TG.c` (a field written twice)
-- under `#guard_msgs`, so the module compiles without the constant.
#guard_msgs (drop error) in
structure TG.c where
  a : Nat
  a : Nat
