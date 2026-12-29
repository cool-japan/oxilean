module
public meta import Lean
public meta section
namespace Nlm.A
syntax zzblm.side := &"left" <|> &"right"
namespace B
syntax (name := zzblm) "zzklm" (ppSpace zzblm.side)? : term
end B
syntax (name := zzblm) "zzjlm" "*"? (ppSpace zzblm.side)? : tactic
end Nlm.A
namespace Nlm
open Lean Parser Term
def zzdlm.alts : Parser :=
  leading_parser withPosition <| ppRealGroup <| many1Indent (ppSpace >> ppGroup matchAlt)
@[term_parser]
def zzdlm := leading_parser:maxPrec
  ppAllowUngrouped >> unicodeSymbol "λ₁₁" "zznlm" (preserveForPP := true) >> zzdlm.alts
end Nlm
example (zzklm : Nat) : Nat := zzklm
example (zzjlm : Nat) : Nat := zzjlm
example (zznlm : Nat) : Nat := zznlm
