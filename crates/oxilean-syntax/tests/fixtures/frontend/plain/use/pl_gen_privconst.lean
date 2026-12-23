-- W11 S4v, third run, third instance (`checkNotAlreadyDeclared`,
-- `Lean/Elab/DeclModifiers.lean:29-50`: a private declaration cannot shadow a non-private one
-- and vice versa): after `private def foo` the public name `foo` of a `syntax (name := foo)`
-- is refused ("a private declaration `foo` has already been declared", `:47-49`: `env.contains
-- (mkPrivateName env declName)`); a free name registers.
private def foo : Nat := 0
syntax (name := fooFree) "tokVa" : term
#check (tokVa)
syntax (name := foo) "tokVb" : term
#check (tokVb)
