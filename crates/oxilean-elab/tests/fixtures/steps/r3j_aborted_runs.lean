-- An aborted all_goals / <;> / any_goals: which goals Lean reports as unsolved, and when its kernel
-- rejects the declaration (goals of an earlier run dropped by the abort; release fixer of round 3).

-- early run leaves goals, last run fails
theorem ar1 (p q : Prop) (hp : p) (hq : q) : (p ∧ q) ∧ q := by
  constructor
  all_goals constructor
  all_goals exact hp

-- middle run fails, last run leaves goals
theorem ar2 (p q : Prop) (hp : p) (hq : q) : (p ∧ q) ∧ q ∧ (q ∧ p) := by
  refine ⟨?_, ?_, ?_⟩
  all_goals constructor

-- <;> form: first run leaves goals, last run fails
theorem ar3 (p q : Prop) (hp : p) (hq : q) : (p ∧ q) ∧ q := by
  constructor <;> constructor

-- <;> form: middle run fails, last run leaves goals
theorem ar4 (p q : Prop) (hp : p) (hq : q) : (p ∧ q) ∧ q ∧ (q ∧ p) := by
  refine ⟨?_, ?_, ?_⟩ <;> constructor

-- any_goals failing on three goals
theorem ar5 (p q r : Prop) (hr : r) : (p ∧ q) ∧ p := by
  refine ⟨⟨?_, ?_⟩, ?_⟩
  any_goals exact hr

-- all goals of all_goals fail
theorem ar6 (p q r : Prop) (hr : r) : p ∧ q := by
  constructor
  all_goals exact hr

-- all_goals failing on the first, last succeeds with no goals; then more tactics
theorem ar7 (p q : Prop) (hq : q) : p ∧ q := by
  constructor
  all_goals exact hq
  exact hq

-- first run leaves goals, middle run fails, last run closes its goal (no goals remain)
theorem ar8 (p q : Prop) (hp : p) (hq : q) : (p ∧ q) ∧ q ∧ p := by
  refine ⟨?_, ?_, ?_⟩
  all_goals first | constructor | exact hp

-- the aborted all_goals inside a focusing dot
theorem ar9 (p q : Prop) (hp : p) (hq : q) : ((p ∧ q) ∧ q) ∧ p := by
  constructor
  · constructor
    all_goals constructor
  · exact hp
