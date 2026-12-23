-- W11 S4v, seventh run (finding B3-F3): a macro that expands to two parser-typed definitions
-- whose names stand in the place of the `declId` node, at the root and inside a namespace,
-- each followed by a `syntax` item that uses both names.
macro "mk_pd " x:ident " := " s:str : command => `(def $x : Lean.ParserDescr := Lean.ParserDescr.symbol $s)
mk_pd pa := "aaQ"
mk_pd pb := "bbQ"
syntax "zzE0 " pa pb : term
#check (zzE0 aaQ bbQ)
namespace Foo
mk_pd qa := "ccQ"
mk_pd qb := "ddQ"
syntax "zzE1 " qa qb : term
end Foo
#check (zzE1 ccQ ddQ)
