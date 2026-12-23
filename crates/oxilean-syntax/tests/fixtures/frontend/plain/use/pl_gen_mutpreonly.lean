-- R1b-F2: a block of preamble commands only is refused: `open Foo` does not run.
namespace Foo
scoped syntax "zzF" : term
macro_rules | `(zzF) => `(3)
end Foo
#guard_msgs (drop error) in
mutual
open Foo
end
def usesF (zzF : Nat) : Nat := zzF
section
open Foo
example : Nat := zzF
end
