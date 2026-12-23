-- W11 S4v (findings A-F4 = B-F2): the generated kind name avoids a constant Lean generated
-- (`mkUnusedBaseName`, `Lean/Elab/Util.lean:230-241`): `instFoo5` of the anonymous instance
-- makes Lean name the kind `instFoo5_1`. The control `instBar5` before the instance.
declare_syntax_cat inst
syntax "Bar5" : inst
syntax "[inst|" inst "]" : term
#check [inst| Bar5]
class Foo5 where
instance : Foo5 := ⟨⟩
syntax "Foo5" : inst
#check [inst| Foo5]
