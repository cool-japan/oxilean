-- W11 S4v, third run, item 1 (the two-module case): the kind of the imported definition `pd`
-- comes from the summary of `PlGenP` (`decl_kinds`): `pd.free_name` registers, the matcher
-- `pd.match_1` is refused.
import PlGenP
syntax (name := pd.free_name) "zzpdfree" : term
#check (zzpdfree)
syntax (name := pd.match_1) "zzpdmatch" : term
#check (zzpdmatch)
