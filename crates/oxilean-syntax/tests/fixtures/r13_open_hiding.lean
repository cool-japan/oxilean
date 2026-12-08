-- w8e-numbers: which inner `open` forms make scoped tokens available to the parser (toolchain only)
namespace Foo
def x : Nat := 1
def y : Nat := 2
scoped notation "⊠" => 7
end Foo
open Foo in #check ⊠
open scoped Foo in #check ⊠
open Foo hiding x in #check ⊠
open Foo (y) in #check ⊠
open Foo renaming y → z in #check ⊠
#check (open Foo in ⊠)
#check (open Foo hiding x in ⊠)
