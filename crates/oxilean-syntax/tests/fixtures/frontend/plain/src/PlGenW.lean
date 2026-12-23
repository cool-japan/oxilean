-- A stored tactic whose macro names a `let rec`: Lean runs it where `foo` is used.
macro "recw! " x:ident : term => `(let rec $x:ident : Nat → Nat := fun n => n; $x 1)
def foo (h : Nat := by exact recw! go) : Nat := h
