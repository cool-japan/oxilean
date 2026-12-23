-- W11 S4v (findings B-F3, A-F7): a parser definition goes through `checkNotAlreadyDeclared`;
-- `S.rec` is the recursor Lean generated, so the definition is refused and the `syntax` that
-- uses it fails. Control: `S.Free` registers.
structure S where
  x : Nat
def S.Free : Lean.ParserDescr := Lean.ParserDescr.symbol "zzfree"
syntax "aa" S.Free : term
#check aa zzfree
def S.rec : Lean.ParserDescr := Lean.ParserDescr.symbol "zz"
syntax "a" S.rec : term
#check a zz
