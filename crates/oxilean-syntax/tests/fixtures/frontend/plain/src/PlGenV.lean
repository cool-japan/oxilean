-- A macro whose argument names the `let rec` it makes.
macro "recv! " x:ident : term => `(let rec $x:ident : Nat → Nat := fun n => n; $x 1)
