-- W11 S4v (entry 4, finding B-F8): an inherited field of a subobject parent is no constant
-- (`checkIfShadowingStructureField` exists for it, `Lean/Elab/DeclModifiers.lean:256-264`), and
-- namespaces come only from `registerNamePrefixes` of added constants
-- (`Lean/AddDecl.lean:59-72,122`): `Q0.X` is no namespace, `open Q0.X Z` is dropped whole
-- ('unknown namespace'); the control `open Q0 Z` opens `Z`. The name `Q0.X` is refused.
structure P0 where
  X : Nat
structure Q0 extends P0 where
  y : Nat
namespace Z
scoped syntax "zzq" : term
end Z
section
open Q0.X Z
#check (zzq)
end
section
open Q0 Z
#check (zzq)
end
syntax (name := Q0.X) "zzq0x" : term
#check (zzq0x)
