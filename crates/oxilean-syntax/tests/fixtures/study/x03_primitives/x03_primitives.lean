import Lean
/-! w7b-verify: own inputs for the rules added by w7b-engine-gaps (E3 identEq, E7 setLhsPrec, E30 Command.skipUntil,
E22a withFn / adaptCacheableContext) and C7 (generated kind names). Own harness (not copied from g02). -/
open Lean Parser Elab Command

def vShow (s : ParserState) : String :=
  let e := match s.errorMsg with | some m => s!"ERR «{m}»" | none => "OK"
  s!"{e} pos={s.pos.byteIdx} lhsPrec={s.lhsPrec} rec={s.recoveredErrors.size} stack={s.stxStack.toSubarray.toArray.map (·.formatStx none false) |>.toList}"

def vRun (tag : String) (p : ParserFn) (input : String) (s0 : ParserState → ParserState := id) : CommandElabM Unit := do
  let env ← getEnv
  let s := p.run (mkInputContext input "<v>") { env, options := {} } (getTokenTable env) (s0 (mkParserState input))
  logInfo m!"{tag} «{input}» => {vShow s}"

-- E3 identEq: name value, not text; failure without consuming; no forbidden check; no antiquotation (with control)
#eval vRun "I1" (identEq `foo.bar).fn "foo.«bar»"
#eval vRun "I2" (identEq `foo).fn "«fo o»"
#eval vRun "I3" (identEq `foo).fn "foo  "
#eval vRun "I4" (identEq `fun).fn "fun"
#eval vRun "I5" (identEq `foo).fn "x.foo"
#eval vRun "I6" ((identEq `foo) <|> ident).fn "bar"
#eval vRun "I7" (withForbidden "foo" (identEq `foo)).fn "foo"
#eval vRun "I8" (incQuotDepth (identEq `foo)).fn "$x"
#eval vRun "I9" (incQuotDepth ident).fn "$x"
#eval vRun "I10" ((identEq `foo) >> (identEq `foo)).fn "foo foo"

-- E7 setLhsPrec
#eval vRun "L1" (setLhsPrec 5 >> setLhsPrec 9).fn "x"
#eval vRun "L2" (trailingNode `k 40 0 (symbol "+")).fn "+"
#eval vRun "L3" (leadingNode `k 12 (symbol "(") >> setLhsPrec 3).fn "("

-- E30 Command.skipUntil via recover declId (skipUntilWsOrDelim) and universe recovery
#eval vRun "S1" (categoryParser `command 0).fn "def 1x(y : Nat) : Nat := y"
#eval vRun "S2" (categoryParser `command 0).fn "theorem 2t : True := trivial"
#eval vRun "S3" (categoryParser `command 0).fn "def foo.{u, 1v} : Nat := 1"
#eval vRun "S4" (categoryParser `command 0).fn "def foo.{1v w} : Nat := 1"
#eval vRun "S5" (categoryParser `command 0).fn "opaque 1o : Nat"
#eval vRun "S6" (categoryParser `command 0).fn "def 1x{y : Nat} : Nat := y"

-- E22a withFn: info kept; behaviour = f
#eval logInfo m!"W1 {(withFn (fun f => f) (symbol "(" >> symbol ")")).info.firstTokens} vs {(symbol "(" >> symbol ")").info.firstTokens}"
#eval vRun "W2" (withFn (fun f => f) (symbol "(" >> symbol ")")).fn "( ]"
#eval vRun "W3" (withFn lookaheadFn (symbol "(")).fn "("

-- E22a adaptCacheableContext: each field changes the observable result
#eval vRun "A1" (adaptCacheableContext (fun c => { c with quotDepth := 1 }) ident).fn "$x"
#eval vRun "A2" (adaptCacheableContext (fun c => { c with quotDepth := 0 }) ident).fn "$x"
#eval vRun "A3" (adaptCacheableContext (fun c => { c with prec := 51 }) (checkPrec 51)).fn "x"
#eval vRun "A4" (adaptCacheableContext (fun c => { c with prec := 52 }) (checkPrec 51)).fn "x"
#eval vRun "A5" (adaptCacheableContext (fun c => { c with savedPos? := some ⟨1⟩ }) (symbol "(" >> checkColGe >> ident)).fn "(\nfoo"
#eval vRun "A6" (adaptCacheableContext (fun c => { c with savedPos? := some ⟨0⟩ }) (symbol "(" >> checkColGe >> ident)).fn "(\nfoo"

-- C7 generated kind names (uniqueness against public and own private names, all attribute kinds)
local notation "zq1" => (1 : Nat)
local notation "zq1" => (2 : Nat)
notation "zq2" => (1 : Nat)
local notation "zq2" => (2 : Nat)
local notation "zq3" => (1 : Nat)
notation "zq3" => (2 : Nat)
namespace ZN
scoped notation "zq4" => (1 : Nat)
end ZN
notation "zq4" => (2 : Nat)
def vC7 : CommandElabM Unit := do
  let env ← getEnv
  let out : Array String := env.constants.map₂.foldl (fun acc (n : Name) _ =>
    let t := n.toString
    if (t.splitOn "termZq").length > 1 then acc.push t else acc) #[]
  logInfo m!"C7 {out.qsort (· < ·)}"
#eval vC7
