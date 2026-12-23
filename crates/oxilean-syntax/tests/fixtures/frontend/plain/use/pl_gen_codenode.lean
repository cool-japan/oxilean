-- A macro whose code builds the node of `with_decl_name%` without writing the term.
import Lean
structure S where
  a : Nat
syntax (name := S.other) "zzC" : term
macro_rules | `(zzC) => `(3)
example : Nat := zzC
open Lean in
macro "bm! " n:ident e:term : term =>
  return ⟨mkNode ``Lean.Parser.Term.withDeclName #[mkAtom "with_decl_name%", mkNullNode, n, e]⟩
def f : Nat := bm! S (let rec go : Nat → Nat := fun n => n; go 1)
#guard_msgs (drop error) in
syntax (name := S.go) "zz1" : term
example (zz1 : Nat) : Nat := zz1
#check @S.go
