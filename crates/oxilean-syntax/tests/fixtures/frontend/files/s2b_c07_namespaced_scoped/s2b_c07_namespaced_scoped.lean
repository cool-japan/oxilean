import Lean
open Lean Parser
@[scoped term_parser] def Foo.p := leading_parser "spTok" >> numLit
def x1 := spTok 1
open Foo in
def x2 := spTok 2
namespace Foo
def x3 := spTok 3
end Foo
namespace X
@[scoped term_parser] def Foo.q := leading_parser "sqTok" >> numLit
def x4 := sqTok 4
open Foo in
def x5 := sqTok 5
end X
open X.Foo in
def x6 := sqTok 6
section
@[local term_parser] def A.B.lr := leading_parser "lrTok" >> numLit
def x7 := lrTok 7
end
def x8 := lrTok 8
@[scoped term_parser] def _root_.Foo.r := leading_parser "srTok" >> numLit
def x9 := srTok 9
namespace Bar
@[term_parser] def Baz.s := leading_parser "ssTok" >> numLit
end Bar
def x10 := ssTok 10
