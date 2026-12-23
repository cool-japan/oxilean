-- W11 S4v (entry 2, a site not under the rule: identifiers in the body of a parser definition,
-- `command::pdef::elab::resolve_global_in`): inside `namespace W` (no constant) the identifier
-- `instReprT` resolves to the deriving's generated `W.instReprT` (a `Repr`, no `ParserDescr`):
-- Lean refuses `p2` with a type error where the port reads an unknown identifier; neither
-- declares it. The control `p3` is a parser the file declares.
namespace W
structure T where
  x : Nat
deriving Repr
def p2 : Lean.ParserDescr := instReprT
def p3 : Lean.ParserDescr := Lean.ParserDescr.symbol "zzv"
end W
syntax "zzw" W.p3 : term
#check (zzw zzv)
