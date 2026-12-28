import Lean
macro "zzimp" : command => `(def zzf (k : Nat) : Nat := zzgo k
    where zzgo (j : Nat) : Nat := j)
macro "zzimc" : command => `(inductive zzI where
    | zzc (a : Nat))
macro "zzimt " h:ident : term => `(let rec zzg (j : Nat) : Nat := (let rec $h:ident (i : Nat) : Nat := i; $h j); zzg 0)
