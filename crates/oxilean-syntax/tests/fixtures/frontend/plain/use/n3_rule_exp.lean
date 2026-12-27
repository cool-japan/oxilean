syntax "foo1" : command
macro "go2" : command => `(macro_rules | `(foo1) => `(syntax "zzq1" : term)  foo1)
go2
macro_rules | `(zzq1) => `(3)
example : Nat := zzq1
