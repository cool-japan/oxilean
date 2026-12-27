-- S4w part 3c: control of r3c_not_in: no newer rule; the template runs and `zzold` is a token (the last line is a
-- parse error).
macro "foo1" : command => `(notation "zzold" => 5)
def zzdummy := 1 in
foo1
example (zzold : Nat) : Nat := zzold
