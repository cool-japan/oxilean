import Lean
-- audit-cost/ih2.lean part D: the `open Foo in` of a command is in force while that command is parsed (C at u8)
namespace Foo
def userQ : Lean.Parser.Parser := Lean.Parser.ident
end Foo
open Foo in def u8 : Lean.MacroM Lean.Syntax := `(userQ| abc)
#check 1
