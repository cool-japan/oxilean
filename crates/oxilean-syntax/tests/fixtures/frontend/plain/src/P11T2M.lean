import Lean
macro "zzref" : command => `(def _root_.zzR.zzx := 1)
#guard_msgs (drop error) in
zzref
#guard_msgs (drop error) in
def _root_.zzR2._root_.zzx := 1
macro "zzrefs" : command => `(syntax (name := _root_.zzR3.c) "zzk90" : term)
#guard_msgs (drop error) in
zzrefs
def _root_.zzR4.zzx := 1
namespace N.N
local syntax (name := X.c) "zzin66" : command
syntax X.a := "zzin67"
scoped syntax "zzuse67" X.a : term
@[local term_parser] def zzloc : Lean.Parser.Parser := Lean.Parser.node `N.N.X.l ("zzin68" >> Lean.Parser.ident)
end N.N
