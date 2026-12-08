import Lean
open Lean Parser
@[local term_parser] def Foo.lp := leading_parser "lpTok" >> numLit
def e1 := lpTok 1
namespace Foo
def e2 := lpTok 2
end Foo
def e3 := lpTok 3
section
@[local term_parser] def Bar.lq := leading_parser "lqTok" >> numLit
def e4 := lqTok 1
end
def e5 := lqTok 2
