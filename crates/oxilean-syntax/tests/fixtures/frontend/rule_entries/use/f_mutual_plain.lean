namespace Foo
scoped syntax "zzz_mut" : term
end Foo

mutual
def mutA : Nat → Nat
  | 0 => 0
  | n+1 => mutB n
def mutB : Nat → Nat
  | 0 => 1
  | n+1 => mutA n
end
open Foo
#check_failure zzz_mut
