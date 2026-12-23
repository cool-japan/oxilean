-- Eighth run: an atomic parent that is a section variable whose type coerces to a sort, a
-- structure of another name.
structure Y where
  y : Nat
structure Q2 where
  Glob : Nat
structure Q where
  a : Nat
instance : CoeSort Y Type := ⟨fun _ => Q2⟩
structure S0 extends Q where
  s : Nat
syntax (name := S0.Glob) "zzS0" : term
section
variable (Q : Y)
structure S extends Q where
  s : Nat
end
#guard_msgs (drop error) in
syntax (name := S.Glob) "zzS1" : term
example (zzS1 : Nat) : Nat := zzS1
