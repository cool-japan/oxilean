-- A template whose expansion is several commands (a null node, `elabCommand` on each):
-- `set_option` and `section`/`end` take no scope of their own.
macro "inner_m" : command => `(syntax (name := kkm) "tokm" : term)
macro "two_then" : command => `(set_option pp.all true
inner_m)
macro "inner_n" : command => `(syntax (name := kkn) "tokn" : term)
macro "sec_then" : command => `(section
end
namespace Z
end Z
inner_n)
macro "both" : command => `(syntax (name := kkp) "tokp" : term
syntax (name := kkq) "tokq" : term)
two_then
sec_then
both
#check tokm
#check tokn
#check tokp
#check tokq
