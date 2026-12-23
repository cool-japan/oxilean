declare_syntax_cat barcat

syntax ident : barcat

#check `(barcat| x)

private def foocat.quot : Nat := 1

declare_syntax_cat foocat

syntax ident : foocat

#check `(foocat| x)
