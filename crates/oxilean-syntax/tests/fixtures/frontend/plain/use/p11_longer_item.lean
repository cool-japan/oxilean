import Lean
namespace Nlo1
syntax zzblo1.side := &"left" <|> &"right" <|> &"zzilo1"
syntax (name := zzblo1) "zzklo1" "*"? (ppSpace zzblo1.side)? : tactic
macro_rules
  | `(tactic| zzklo1 $[*]? $[$_:zzblo1.side]?) => `(tactic| trivial)
example : True := by zzklo1* left
end Nlo1
example (zzklo1 : Nat) : Nat := zzklo1
