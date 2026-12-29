import Lean
-- names behind the namespace of `open`
section
namespace A
def zzx := 1
macro "zzo1 " x:ident : command => `(open A ($x))
end A
end
section
namespace B
def zzy := 1
end B
macro "zzo2 " x:ident : command => `(export Lean ($x))
end
-- rules of the file for a kind of its own
section
syntax "zzr1" : command
namespace C
scoped syntax "zzcs" : term
end C
end
-- local private kind inside
section
namespace D
local macro (name := D.k) "zzp1" : command => `(notation "zzold102" => 0)
macro (name := k) "zzp2" : command => `(notation "zzold103" => 0)
zzp2
end D
example (zzold103 : Nat) : Nat := zzold103
end
-- a name written twice in the namespace and its private twin
section
namespace E
private def X.a := 1
macro "zze1" : command => `(scoped syntax (name := X.a) "zze2" : term)
zze1
example (zze2 : Nat) : Nat := zze2
open X
example (zze2 : Nat) : Nat := 0
end E
end
