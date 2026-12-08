/-! w7b-verify: constructed choice nodes for E25a (insertion history decides the child order: newest first).
Every `#check` below parses to a choice node whose child order is the claim. Elaboration errors (ambiguity) are
expected and irrelevant. -/

namespace ZA
scoped notation:65 a:66 " +++ " b:66 => (a, b)
end ZA
namespace ZB
scoped notation:65 a:66 " +++ " b:66 => [a, b]
end ZB

-- c1: open A B activates ZA then ZB: ZB newest -> ZB first
section
open ZA ZB
#check 1 +++ 2
end

-- c2: open B A -> ZA first
section
open ZB ZA
#check 1 +++ 2
end

-- c3: separate commands, A then B -> ZB first
section
open ZA
open ZB
#check 1 +++ 2
-- c4: re-activating ZA (already active) inserts nothing -> still ZB first
open ZA
#check 1 +++ 2
end

-- c5: parse-time open ... in: ZA inserted for the body only, as newest -> ZA first
section
open ZB
open ZA in #check 1 +++ 2
-- c6: after the `in`, back to ZB only (no choice)
#check 1 +++ 2
end

-- c7: namespace X.Y activates X then X.Y
namespace ZX
scoped notation:65 a:66 " *** " b:66 => (a, b)
end ZX
namespace ZX.ZY
scoped notation:65 a:66 " *** " b:66 => [a, b]
end ZX.ZY
namespace ZX.ZY
#check 1 *** 2
end ZX.ZY

-- c8: global in-file vs local in-file: the later one is newest
notation:65 a:66 " %%% " b:66 => (a, b)
section
local notation:65 a:66 " %%% " b:66 => [a, b]
#check 1 %%% 2
end

-- c9: two scoped notations of one namespace, source order: the second (kind with _1) is newest
namespace ZC
scoped notation:65 a:66 " &&& " b:66 => (a, b)
scoped notation:65 a:66 " &&& " b:66 => [a, b]
end ZC
open ZC in #check 1 &&& 2

-- c10: in-file global (newer) vs scoped activated later: activation time wins
namespace ZD
scoped notation:65 a:66 " ^^^ " b:66 => (a, b)
end ZD
notation:65 a:66 " ^^^ " b:66 => [a, b]
section
open ZD
#check 1 ^^^ 2
end

-- c11: leading parsers, same token, indexed by the token: newest first
notation "⟪" a "⟫ₐ" => (a, a)
section
local notation "⟪" a "⟫ₐ" => [a]
#check ⟪1⟫ₐ
end

-- c12: end restores the enclosing state; re-activation after end inserts again as newest
section
open ZB
section
open ZA
end
open ZA
#check 1 +++ 2
end
