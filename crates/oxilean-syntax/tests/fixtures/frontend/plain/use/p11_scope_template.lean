import Lean
namespace N
macro "zzm15" : command => `(scoped syntax (name := X.c) "zzk15" : term)
zzm15
example (zzk15 : Nat) : Nat := zzk15
section
open X
example (zzk15 : Nat) : Nat := 0
end
end N
open N
example (zzk15 : Nat) : Nat := zzk15
namespace N.X
example (zzk15 : Nat) : Nat := 0
end N.X
