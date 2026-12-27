-- S4w part 3c: the later part stands inside another macro's expansion (`wrap1` expands to `foo1`).
macro "foo1" : command => `(notation "zzold" => 5)
macro "wrap1" : command => `(foo1)
macro_rules | `(foo1) => `(def zzdummy := 1) in
wrap1
example (zzold : Nat) : Nat := zzold
