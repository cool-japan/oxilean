import Lean
-- a10_after
section
namespace Na10
macro (name := X.c) "zzk10" : command => `(notation "zzold10" => 0)
syntax (name := Na10.X.c) "zzin10" : command
zzk10
end Na10
example (zzold10 : Nat) : Nat := zzold10
end
-- a12_def
section
namespace Na12
def Na12.X.c : Nat := 0
macro (name := X.c) "zzk12" : command => `(notation "zzold12" => 0)
zzk12
end Na12
example (zzold12 : Nat) : Nat := zzold12
end
-- a16_reenter
section
namespace Na16
namespace X
end X
section
open X
scoped syntax (name := X.c) "zzk16" : term
example (zzk16 : Nat) : Nat := 0
section
example (zzk16 : Nat) : Nat := 0
end
end
example (zzk16 : Nat) : Nat := zzk16
section
namespace X
scoped syntax (name := Y.c) "zzk17" : term
example (zzk17 : Nat) : Nat := zzk17
example (zzk16 : Nat) : Nat := 0
end X
end
open X.Y
example (zzk17 : Nat) : Nat := 0
end Na16
example (zzk17 : Nat) : Nat := zzk17
end
-- a19_weak
section
namespace Na19
with_weak_namespace X scoped syntax (name := Y.c) "zzk19" : term
example (zzk19 : Nat) : Nat := zzk19
section
open X
example (zzk19 : Nat) : Nat := zzk19
end
open X.Y
example (zzk19 : Nat) : Nat := 0
end Na19
end
-- a20_binder
section
namespace Na20
scoped binder_predicate (name := X.c) x " zzk20 " y:term => `($x < $y)
example (zzk20 : Nat) : Nat := zzk20
open X
example (zzk20 : Nat) : Nat := 0
end Na20
end
-- a21_mutual
section
open Lean Parser
namespace Na21
mutual
@[scoped term_parser] def X.a : Parser := leading_parser "zzk21"
def X.b : Nat := 0
end
example (zzk21 : Nat) : Nat := zzk21
section
open X
example (zzk21 : Nat) : Nat := 0
end
mutual
@[scoped term_parser] def Y.a : Parser := leading_parser "zzk22"
def Z.b : Nat := 0
end
example (zzk22 : Nat) : Nat := 0
end Na21
end
