-- S4w part 3c: a scoped macro rule for a kind whose template the file holds; an earlier part of the command opens
-- its namespace. Lean: the activated rule is tried first, the later part is a definition, `zzold` is no token.
macro "foo1" : command => `(notation "zzold" => 5)
namespace Foo
scoped macro_rules | `(foo1) => `(def zzdummy := 1)
end Foo
open Foo in
foo1
example (zzold : Nat) : Nat := zzold
