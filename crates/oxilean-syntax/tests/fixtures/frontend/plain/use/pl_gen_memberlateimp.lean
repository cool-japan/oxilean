-- Eighth run, finding B-F1 across modules: the constructor `TG.c` of the importer.
import PlGenG
inductive TG where
  | c (n : Nat)
syntax (name := TG.c.Other) "zzO" : term
#guard_msgs (drop error) in
syntax (name := TG.c.inj) "zzI" : term
def usesI (zzI : Nat) : Nat := zzI
