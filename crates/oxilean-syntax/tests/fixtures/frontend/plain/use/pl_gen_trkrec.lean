structure GS where
  x : Nat

structure GS.free where
  b : Nat

syntax (name := GS.free.b) "tokRf" : term

structure GS.rec where
  b : Nat

syntax (name := GS.rec.b) "tokRb" : term

#check tokRb
