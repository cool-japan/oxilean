import Lean
/-! w7b-engine-gaps part 4: primitives without a rule (identEq, setLhsPrec, Command.skipUntil via recover,
withFn, adaptCacheableContext). Each `#eval` runs a ParserFn directly on a fresh state with the environment's
token table and prints: ok/error, the error message, the end position, lhsPrec, the number of recovered errors
and the syntax stack (raw Syntax). -/
open Lean Parser Elab Command

def showState (s : ParserState) : String :=
  let err := match s.errorMsg with | some e => s!"ERROR «{e}»" | none => "OK"
  s!"{err} pos={s.pos.byteIdx} lhsPrec={s.lhsPrec} recovered={s.recoveredErrors.size} stack={s.stxStack.toSubarray.toArray.map (·.formatStx none false) |>.toList}"

def runFn (p : ParserFn) (input : String) (s0 : ParserState → ParserState := id) : CommandElabM Unit := do
  let env ← getEnv
  let ictx := mkInputContext input "<input>"
  let s := p.run ictx { env, options := {} } (getTokenTable env) (s0 (mkParserState input))
  logInfo m!"«{input}» => {showState s}"

-- identEq
#eval runFn (identEq `foo).fn "foo"
#eval runFn (identEq `foo).fn "bar"
#eval runFn (identEq `foo).fn "«foo»"
#eval runFn (identEq `foo).fn "foo.bar"
#eval runFn (identEq `foo).fn "(x)"
#eval runFn (identEq `foo).fn "def"
#eval runFn (identEq `foo.bar).fn "foo.bar"
-- forbidden raw text: identFn refuses `zzq` inside withForbidden, identEq does not check
#eval runFn (withForbidden "zzq" (identEq `zzq)).fn "zzq"
#eval runFn (withForbidden "zzq" ident).fn "zzq"
-- non-consuming failure inside <|>
#eval runFn ((identEq `foo) <|> (identEq `bar)).fn "bar"
#eval logInfo m!"identEq firstTokens: {(identEq `foo).info.firstTokens} ; collectTokens: {(identEq `foo).info.collectTokens []}"

-- identEq reachable from `syntax` through a Parser constant
meta def w7ieFoo : Parser := identEq `foo
syntax "@ie" w7ieFoo : term
#eval do
  let env ← getEnv
  for inp in ["@ie foo", "@ie bar", "@ie «foo»", "@ie $x"] do
    match runParserCategory env `term inp with
    | .ok stx => logInfo m!"OK «{inp}» => {stx}"
    | .error e => logInfo m!"FAIL «{inp}» => {e}"

-- setLhsPrec: sets lhsPrec when no error is pending; leaves it alone on an error state
#eval runFn (setLhsPrec 77).fn "("
#eval runFn (setLhsPrecFn 77) "(" (fun s => s.mkUnexpectedError "pending error")
#eval runFn (leadingNode `k 33 (symbol "(")).fn "("
#eval runFn (leadingNode `k 33 (symbol "(")).fn ")"
-- inside andthen the setLhsPrec after a failing node is not run at all (andthenFn short-circuits)
#eval runFn (symbol ")" >> setLhsPrec 55).fn "("

-- Command.skipUntil (private; reached through `recover declId skipUntilWsOrDelim` of def/theorem/... and
-- `recover ident (skipUntil ws/,/})` of declId universes)
#eval runFn (categoryParser `command 0).fn "def 1x : Nat := 1"
#eval runFn (categoryParser `command 0).fn "def a(b : Nat) := 1"
#eval runFn (categoryParser `command 0).fn "def foo.{u, 1v, w} : Nat := 1"
#eval runFn (categoryParser `command 0).fn "def := 1"

-- withFn: same info, new function
#eval logInfo m!"withFn keeps info: {(withFn atomicFn (symbol "(")).info.firstTokens} vs {(symbol "(").info.firstTokens}"
#eval runFn (withFn atomicFn ((symbol "(") >> (symbol ")"))).fn "( ]"
#eval runFn ((symbol "(") >> (symbol ")")).fn "( ]"

-- adaptCacheableContext: runs p with prec / quotDepth / suppressInsideQuot / savedPos? / forbiddenTks changed
#eval runFn (adaptCacheableContext (fun c => { c with prec := 100 }) (checkPrec 50)).fn "("
#eval runFn (adaptCacheableContext (fun c => { c with prec := 10 }) (checkPrec 50)).fn "("
#eval runFn (adaptCacheableContext (fun c => { c with forbiddenTks := #["foo"] }) ident).fn "foo"
#eval runFn (adaptCacheableContext (fun c => { c with savedPos? := some ⟨0⟩ }) (symbol "(" >> checkColGt >> ident)).fn "(\nfoo"
#eval runFn (adaptCacheableContext (fun c => { c with savedPos? := none }) (symbol "(" >> checkColGt >> ident)).fn "(\nfoo"
