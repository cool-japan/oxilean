-- Macro scope numbers of nested template expansions (step S4d, entry 1): the hygienic kind of
-- `syntax (name := k)` takes the scope of the expansion that made it.
macro "inner_a" : command => `(syntax (name := kka) "toka" : term)
macro "outer_a" : command => `(inner_a)
macro "inner3" : command => `(syntax (name := kk3) "tok3" : term)
macro "mid3" : command => `(inner3)
macro "outer3" : command => `(mid3)
macro "single_e" : command => `(syntax (name := kke) "toke" : term)
namespace N
outer_a
end N
section
outer3
end
#check (1 : Nat)
single_e
#check toka
#check tok3
#check toke
