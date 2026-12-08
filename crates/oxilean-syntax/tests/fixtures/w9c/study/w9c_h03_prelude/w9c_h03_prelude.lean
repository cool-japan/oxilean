prelude
set_option autoImplicit false
universe u
inductive MyBool : Type where
  | t | f
def x : MyBool := MyBool.t
syntax "mytok" : term
