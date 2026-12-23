-- `syntax (name := Bar._b)` elaborates `def Bar._b`, which opens `namespace Bar`; the state is a
-- gap from the command on (rule (c)), the trees are compared.
namespace Foo
scoped syntax "zzq" : term
end Foo
syntax (name := Bar._b) "zza" : term
open Bar Foo
macro_rules | `(zzq) => `(5)
example : Nat := zzq
