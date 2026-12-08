import Lean
open Lean Elab Command in
elab "#ctx" : command => do
  let s ← getScope
  logInfo m!"opens={s.openDecls.map toString}"
namespace A.B
def x : Nat := 1
end A.B
namespace A
export B (x)
end A
namespace C
def x : Nat := 2
def z : Nat := 3
end C
namespace D
namespace C
def x : Nat := 4
end C
end D
-- alias target chosen
section
open A (x)
#ctx
end
section
open A renaming x → y
#ctx
end
-- ambiguous identifier: `C` names D.C and C inside namespace D
namespace D
section
open C (x)
#ctx
end
section
open C (z)
#ctx
end
end D
-- hiding an unknown name
section
open C hiding w
#ctx
end
section
open C hiding z
#ctx
end
