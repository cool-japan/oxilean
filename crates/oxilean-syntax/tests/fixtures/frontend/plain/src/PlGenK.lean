module
public section
macro "wm! " n:ident x:ident : term =>
  `(with_decl_name% $n (let rec $x:ident : Nat → Nat := fun n => n; $x 1))
end
