syntax "foo1" : command
macro_rules | `(foo1) => `(syntax "zzq1" : term) in
foo1
macro_rules | `(zzq1) => `(3)
example : Nat := zzq1
