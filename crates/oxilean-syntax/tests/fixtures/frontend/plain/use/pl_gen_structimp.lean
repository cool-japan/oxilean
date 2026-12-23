-- W11 S4v (entry 4, the two-module case): below the imported structure without parents `PL`
-- (the summary's `parentless`), a free lowercase name registers and `PL.casesOn` (on the
-- closed list) is refused.
import PlGenP
syntax (name := PL.free_name) "zzplfree" : term
#check (zzplfree)
syntax (name := PL.casesOn) "zzplcases" : term
#check (zzplcases)
