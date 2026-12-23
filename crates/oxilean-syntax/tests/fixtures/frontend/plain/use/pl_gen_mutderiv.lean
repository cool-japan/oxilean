-- Eighth run, finding A-N1: the instance name of a `deriving` clause in a `mutual` block is made
-- in the block's namespace, not in the element's.
mutual
inductive N.A where
  | a
  deriving Repr
inductive B where
  | b
end
syntax (name := M0.instReprA) "zzC0" : term
#guard_msgs (drop error) in
syntax (name := instReprA) "zzD0" : term
example (zzD0 : Nat) : Nat := zzD0
