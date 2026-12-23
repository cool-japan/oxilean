structure GQ where
  x : Nat

structure GP extends GQ where
  y : Nat

structure GP.free where
  a : Nat

syntax (name := GP.free.a) "tokPf" : term

structure GP.x where
  a : Nat

syntax (name := GP.x.a) "tokPa" : term

#check tokPa
