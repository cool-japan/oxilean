-- S4w part 3c (a form that was safe before): the newer rule and the template both make a syntax.
macro "foo1" : command => `(syntax "zzold" : term)
macro_rules | `(foo1) => `(syntax "zznew" : term) in
foo1
example (zzold : Nat) : Nat := zzold
example (zznew : Nat) : Nat := zznew
