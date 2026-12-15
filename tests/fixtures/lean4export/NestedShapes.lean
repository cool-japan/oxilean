/-!
# Three nested inductives Lean's kernel accepts (C25, C28, C29 of TODO_VERIFY.md)

Each declaration below is ordinary Lean: the elaborator wrote it and Lean's
kernel checked it (nothing is added with `debug.skipKernelTC`). The exports
are POSITIVE fixtures: every declaration must verify.

Through 0.1.7 the legacy nested path of `oxilean-kernel`
(`inductive::nested`, `verify_nested_bundle`) rejected all three; since
wave E1 the export replay adds every inductive block through the port of
Lean's `add_inductive` (`inductive::lean`) and verifies them.
-/
set_option autoImplicit false

universe u

namespace NestedShapes

/-- A container of its own, itself nested through `List`. -/
inductive Arr (α : Type) | mk : List α → Arr α

/-- C25: a container nested twice. Lean makes ONE auxiliary type for
`List C25T`, also where it meets `List C25T` again inside the auxiliary copy
of `Arr`; the export lists three recursors. -/
inductive C25T | mk : List C25T → Arr C25T → C25T

/-- A universe-polymorphic list of its own. -/
inductive LU (α : Type u) | nil | cons (a : α) (t : LU α)

/-- C28: a universe-polymorphic nested inductive; the auxiliary type takes
the family's universe parameter. -/
inductive NU : Type u | mk : LU.{u} NU → NU

/-- C29: the order of nested occurrences. `List C29T` comes first, then
`Option (List C29T)`, whose auxiliary type mentions the first one. -/
inductive C29T | mk : List C29T → Option (List C29T) → C29T

end NestedShapes
