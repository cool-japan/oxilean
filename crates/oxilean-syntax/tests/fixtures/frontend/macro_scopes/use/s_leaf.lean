-- A template whose expansion runs a declaration before a nested template: the declaration's
-- elaborator takes scopes the port does not count (the named gap MacroScopeUnknown).
macro "inner_l" : command => `(syntax (name := kkl) "tokl" : term)
macro "leaf_then" : command => `(def zzq := 1
inner_l)
#check (2 : Nat)
leaf_then
#check tokl
