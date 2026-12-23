-- W11 S4v (rule (e), the congruence names): `congr_simp` and `hcongr_<n>` are reserved below
-- every existing constant (`Lean/Meta/CongrTheorems.lean:408-411` asks only `env.contains p`);
-- below an absent constant, and with a suffix that is no number, the names register.
syntax (name := Nat.noSuchConst.congr_simp) "tkC" : term
syntax (name := Nat.add.hcongr_x) "tkD" : term
syntax (name := Nat.add.congr_simp) "tkA" : term
def g (n : Nat) : Nat := n
syntax (name := g.hcongr_1) "tkF" : term
#check (tkA)
#check (tkC)
#check (tkD)
