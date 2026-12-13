import Batteries.Tactic.Alias

namespace AliasT

syntax inP := " in " ident

alias inQ := inP

@[deprecated (since := "2026-10-10")]
alias inD := inP

syntax (name := cmdQ) "#aliasq " ident (inQ)? : command

def tr : Lean.TrailingParserDescr :=
  Lean.ParserDescr.trailingNode `AliasT.trK 0 0 (Lean.ParserDescr.symbol " +++ ")

alias trQ := tr

def n : Nat := 3

alias nQ := n

private alias inPriv := inP

syntax (name := cmdPriv) "#aliaspriv " ident (inPriv)? : command

end AliasT

alias AliasT.inR := inP

syntax (name := AliasT.cmdR) "#aliasr " ident (AliasT.inR)? : command
