import Lean
-- a15_unscoped
section
namespace N0
macro "zzm15x0" : command => `(syntax (name := X.c) "zzk15" : term)
zzm15x0
open X
end N0
open N0.X
namespace N0.X
scoped syntax "zzk15b" : term
end N0.X
example (zzk15b : Nat) : Nat := 0
end
-- a15_macro
section
namespace N1
macro "zzm15x1" : command => `(notation (name := X.Y.c) "zzk15" => 1)
zzm15x1
open X
open X.Y
end N1
open N1.X
end
-- a15_abbrev
section
namespace N2
macro "zzm15x2" : command => `(syntax X.c := "zzk15")
zzm15x2
open X
end N2
end
-- a15_def
section
namespace N3
macro "zzm15x3" : command => `(def X.c : Nat := 0)
zzm15x3
open X
end N3
end
