-- W11 S4v, seventh run (finding B3-F3 of the check of the sixth run, its probe B3_nsmacro): a
-- definition whose identifier a macro puts in the place of the `declId` node
-- (`expandDeclIdCore`: an identifier is the name itself), inside a namespace. Lean accepts
-- every one (`Foo.b1`, `Foo.b2`, `Nat.a1`), and the free name after them registers.
macro "mk_def " x:ident " := " v:term : command => `(def $x := $v)
namespace Foo
mk_def b1 := 1
mk_def b2 := 2
end Foo
namespace Nat
mk_def a1 := 1
end Nat
#check Foo.b1
#check Foo.b2
#check Nat.a1
syntax (name := Foo.other) "zzD0" : term
#check (zzD0)
