namespace Foo
scoped syntax "zzz_mut" : term
end Foo

mutual
open Foo
def mutA : Nat → Nat
  | 0 => 0
  | n+1 => mutB n
def mutB : Nat → Nat
  | 0 => 1
  | n+1 => mutA n
end

#check_failure zzz_mut
