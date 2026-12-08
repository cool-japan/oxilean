/-
Header of the token oracle of `crates/oxilean-syntax` (task 1.3, `tests/token_lean.rs`).

The test `token_fixture_is_what_real_lean_prints` writes one Lean file per group of
`token_cases.txt`: this header, then the group's commands and one `#eval` per run of inputs
(`lexProbe`, `leafProbe`, `cacheProbe`, `classProbe`). It runs Lean v4.37.0-rc1 on each file and
assembles the lines printed here into `token_fixture.out`; `tests/token_lean.rs` replays every line
against the Rust port.

Printed lines (fields separated by a tab):
  @@TABLE <hex token>,<hex token>,…           the token table of the environment (`getTokenTable`)
  @@LEX   <index> <record> <record> …          the token stream of an input (see `lexLoop`)
  @@LEAF  <index> <fn>=<record> …              each leaf parser function on the input
  @@CACHE <index> <record> …                   the token cache scenarios (see `cacheProbe`)
  @@CLASS <code point> <flags>                 the character classes of one character

A record of a token: `<reader><kind>@<info>:<value>:<flags>…` with
  reader  T `tokenFn`, R `rawIdentFn`, F `fieldIdxFn` (stream only);
  kind    tok (atom), ident, num, sci, str, char, name, field, hexnum;
  info    `leadStart-leadStop,pos-endPos,trailStart-trailStop` of the atom (UTF-8 byte offsets),
          `S…` synthetic, `N` none;
  value   the atom's text in hexadecimal UTF-8; for an identifier `<hex raw text>=<name>` with the
          structural name encoding of `name_fixture.lean`;
  flags   `checkTailWs`, `checkTailNoWs`, `checkTailLinebreak` of the token (`w`, `n`, `l` or `-`).
A record of an error: `ERROR@<start>:<pos>:<stack size>/<stack size before>:<top>:<hex message>:<unexpected token>`.
`tc=<start>-<stop>` is the token cache of the state after the call.
Inputs are parsed without line-ending normalisation (`normalizeLineEndings := false`): the token
reader sees the text as it is.
-/
import Lean
open Lean Parser Elab Command
-- Some preamble commands of the W6a groups mention undefined names (`infixl:80 " '' " => f`).
set_option quotPrecheck false

def hexDigit (n : Nat) : Char := if n < 10 then Char.ofNat (48 + n) else Char.ofNat (87 + n)

def hex (s : String) : String :=
  s.toUTF8.foldl (fun acc b => (acc.push (hexDigit (b.toNat / 16))).push (hexDigit (b.toNat % 16))) ""

def enc (n : Name) : String :=
  match n with
  | .anonymous => "-"
  | n => "/".intercalate (n.components.map fun c =>
      match c with
      | .str _ s => "s" ++ hex s
      | .num _ k => "n" ++ toString k
      | .anonymous => "?")

def kindName (k : SyntaxNodeKind) : String :=
  if k == numLitKind then "num"
  else if k == scientificLitKind then "sci"
  else if k == strLitKind then "str"
  else if k == charLitKind then "char"
  else if k == nameLitKind then "name"
  else if k == fieldIdxKind then "field"
  else if k == hexnumKind then "hexnum"
  else "node:" ++ enc k

def infoText : SourceInfo → String
  | .original lead pos trail endPos =>
    s!"{lead.startPos.byteIdx}-{lead.stopPos.byteIdx},{pos.byteIdx}-{endPos.byteIdx},{trail.startPos.byteIdx}-{trail.stopPos.byteIdx}"
  | .synthetic pos endPos canonical =>
    s!"S{pos.byteIdx}-{endPos.byteIdx}{if canonical then "c" else ""}"
  | .none => "N"

def flags (stx : Syntax) : String :=
  (if checkTailWs stx then "w" else "-") ++ (if checkTailNoWs stx then "n" else "-") ++
    (if checkTailLinebreak stx then "l" else "-")

def stxText : Syntax → String
  | .atom info v => s!"tok@{infoText info}:{hex v}"
  | .ident info raw val _ => s!"ident@{infoText info}:{hex raw.toString}={enc val}"
  | .node info k args =>
    match args.toList, info with
    | [.atom ainfo v], .none => s!"{kindName k}@{infoText ainfo}:{hex v}"
    | _, _ => s!"node:{enc k}#{args.size}"
  | .missing => "missing"

def tokRecord (stx : Syntax) : String := stxText stx ++ ":" ++ flags stx

def tcText (s : ParserState) : String :=
  s!"tc={s.cache.tokenCache.startPos.byteIdx}-{s.cache.tokenCache.stopPos.byteIdx}"

def errRecord (start sz0 : Nat) (s : ParserState) : String :=
  let top := if s.stackSize > sz0 then stxText s.stxStack.back else "-"
  match s.errorMsg with
  | some e =>
    s!"ERROR@{start}:{s.pos.byteIdx}:{s.stackSize}/{sz0}:{top}:{hex (toString e)}:{stxText e.unexpectedTk}"
  | none => "NOERROR"

/-- The record of a state after a call that started at `start` with `sz0` stack elements. -/
def recordAfter (start sz0 : Nat) (s : ParserState) : String :=
  if s.hasError then errRecord start sz0 s ++ "|" ++ tcText s
  else
    let top := if s.stackSize > sz0 then tokRecord s.stxStack.back else "-"
    top ++ s!"|pos={s.pos.byteIdx}|sz={s.stackSize}/{sz0}|" ++ tcText s

def isDotAtom : Syntax → Bool
  | .atom _ v => v == "."
  | _ => false

/-- The token stream: `tokenFn` at every position, except right after a `.` atom that touches the
next character, where Lean's projection and dot-identifier parsers read a field index
(`fieldIdxFn`, when the `.` also touches the token before it and a digit 1-9 follows) or a raw
identifier (`rawIdentFn`, when an identifier starts there). -/
partial def lexLoop (ictx : InputContext) (pmctx : ParserModuleContext) (tks : TokenTable)
    (s : ParserState) (afterDot : Option Bool) (prevEnd : Option Nat) (fuel : Nat)
    (acc : Array String) : Array String :=
  if fuel == 0 then acc.push "FUEL" else
  if s.pos.byteIdx ≥ ictx.endPos.byteIdx then acc else
  let start := s.pos.byteIdx
  let wsBefore := match prevEnd with
    | none => true
    | some e => start > e
  let c := ictx.get s.pos
  let (tag, fn) : String × ParserFn :=
    match afterDot, wsBefore with
    | some dotWs, false =>
      if !dotWs && c.isDigit && c != '0' then ("F", fieldIdxFn)
      else if isIdFirst c || isIdBeginEscape c then ("R", rawIdentFn)
      else ("T", tokenFn [])
    | _, _ => ("T", tokenFn [])
  let sz0 := s.stackSize
  let s := fn.run ictx pmctx tks s
  if s.hasError then acc.push (tag ++ errRecord start sz0 s ++ ":" ++ tcText s) else
  let stx := s.stxStack.back
  let stop := (stx.getTailPos?).map (·.byteIdx) |>.getD s.pos.byteIdx
  let acc := acc.push (tag ++ tokRecord stx ++ s!":{s.pos.byteIdx}:{s.stackSize}:" ++ tcText s)
  let next := if isDotAtom stx then some wsBefore else none
  lexLoop ictx pmctx tks s next (some stop) (fuel - 1) acc

def printTable (tks : TokenTable) : IO Unit :=
  IO.println ("@@TABLE\t" ++ ",".intercalate ((tks.values.map hex).qsort (· < ·)).toList)

def startState (ictx : InputContext) (pmctx : ParserModuleContext) (tks : TokenTable)
    (input : String) : ParserState :=
  whitespace.run ictx pmctx tks (mkParserState input)

def lexProbe (cases : List (Nat × String)) : CommandElabM Unit := do
  let env ← getEnv
  let tks := getTokenTable env
  printTable tks
  for (i, input) in cases do
    let ictx := mkInputContext input "<input>" (normalizeLineEndings := false)
    let pmctx : ParserModuleContext := { env, options := {} }
    let s0 := startState ictx pmctx tks input
    let out := if s0.hasError then #["W" ++ errRecord 0 0 s0 ++ ":" ++ tcText s0]
      else lexLoop ictx pmctx tks s0 none none 10000 #[]
    IO.println ("@@LEX\t" ++ toString i ++ "\t" ++ " ".intercalate out.toList)

def forbidding (tk : String) (p : ParserFn) : ParserFn :=
  adaptCacheableContextFn (fun c => { c with forbiddenTks := #[tk] }) p

/-- The leaf parser functions of the token reader, with the parameters of a case. -/
def leafFns (p1 p2 : String) : List (String × ParserFn) := [
  ("tokenFn", tokenFn []), ("identFn", identFn), ("rawIdentFn", rawIdentFn),
  ("numLitFn", numLitFn), ("scientificLitFn", scientificLitFn), ("strLitFn", strLitFn),
  ("charLitFn", charLitFn), ("nameLitFn", nameLitFn), ("fieldIdxFn", fieldIdxFn),
  ("hexnumFn", hexnumFn), ("symbolFn", symbolFn p1), ("nonReservedSymbolFn", nonReservedSymbolFn p1),
  ("unicodeSymbolFn", unicodeSymbolFn p1 p2), ("identEqFn", identEqFn p1.toName),
  ("identFnForbidden", forbidding p1 identFn), ("tokenFnForbidden", forbidding p1 (tokenFn []))]

def leafProbe (cases : List (Nat × String × String × String)) : CommandElabM Unit := do
  let env ← getEnv
  let tks := getTokenTable env
  printTable tks
  for (i, p1, p2, input) in cases do
    let ictx := mkInputContext input "<input>" (normalizeLineEndings := false)
    let pmctx : ParserModuleContext := { env, options := {} }
    let s0 := startState ictx pmctx tks input
    let start := s0.pos.byteIdx
    let out := (leafFns p1 p2).map fun (name, fn) =>
      name ++ "=" ++ recordAfter start s0.stackSize (fn.run ictx pmctx tks s0)
    IO.println ("@@LEAF\t" ++ toString i ++ "\t" ++ "\t".intercalate out)

/-- `peekToken` as a parser function: its result is pushed as a node `peekOk [token]` or an atom
with the error record, so that it can be read from outside. -/
def peekFn : ParserFn := fun c s =>
  let sz0 := s.stackSize
  let start := s.pos.byteIdx
  let (s, r) := peekToken c s
  match r with
  | .ok stx => s.pushSyntax (mkNode `peekOk #[stx])
  | .error es => s.pushSyntax (mkAtom (errRecord start sz0 es))

def peekText (s : ParserState) : String :=
  match s.stxStack.back with
  | .node _ _ args => "peek=" ++ tokRecord args[0]!
  | .atom _ v => "peek=" ++ v
  | _ => "peek=?"

/-- The token cache scenarios for token `p`:
  1. `tokenFn` with `p` forbidden, on a fresh state;
  2. the same after `tokenFn` read the token and the state was restored (a cache hit);
  3. `peekToken` (its result, position and stack size), then 1 on the state it leaves;
  4. `tokenFn` with `p` added to the token table, fresh and after a cached read;
  5. `tokenFn` with the input ending one byte after the token start, fresh and after a cached read;
  6. `identFn` with `p` forbidden, fresh and after a cached read;
  7. `tokenFn` at the second character of the input (inside the range of the token a cached
     read holds), fresh and after the cached read. -/
def cacheProbe (cases : List (Nat × String × String)) : CommandElabM Unit := do
  let env ← getEnv
  let tks := getTokenTable env
  printTable tks
  for (i, p, input) in cases do
    let ictx := mkInputContext input "<input>" (normalizeLineEndings := false)
    let pmctx : ParserModuleContext := { env, options := {} }
    let s0 := startState ictx pmctx tks input
    let start := s0.pos.byteIdx
    let sz0 := s0.stackSize
    let rd : ParserFn := tokenFn []
    let back (s : ParserState) : ParserState := s.restore sz0 s0.pos
    let cached := back (rd.run ictx pmctx tks s0)
    let tks' := tks.insert p p
    let c1 := recordAfter start sz0 ((forbidding p rd).run ictx pmctx tks s0)
    let c2 := recordAfter start sz0 ((forbidding p rd).run ictx pmctx tks cached)
    let s3 := peekFn.run ictx pmctx tks s0
    let peek := peekText s3 ++ s!"|pos={s3.pos.byteIdx}|sz={s3.stackSize}/{sz0}|" ++ tcText s3
    let c3 := recordAfter start sz0 ((forbidding p rd).run ictx pmctx tks s3.popSyntax)
    let c4a := recordAfter start sz0 (rd.run ictx pmctx tks' s0)
    let c4b := recordAfter start sz0 (rd.run ictx pmctx tks' cached)
    let e : String.Pos.Raw := ⟨start + 1⟩
    let (c5a, c5b) :=
      if h : e ≤ input.rawEndPos then
        let ictx5 := InputContext.mk input "<input>" (endPos := e) (endPos_valid := h)
        (recordAfter start sz0 (rd.run ictx5 pmctx tks s0),
         recordAfter start sz0 (rd.run ictx5 pmctx tks cached))
      else ("-", "-")
    let c6a := recordAfter start sz0 ((forbidding p identFn).run ictx pmctx tks s0)
    let c6b := recordAfter start sz0 ((forbidding p identFn).run ictx pmctx tks cached)
    let (c7a, c7b) :=
      if start < input.utf8ByteSize then
        let b := input.toUTF8.get! start
        let w := if b < 0x80 then 1 else if b < 0xE0 then 2 else if b < 0xF0 then 3 else 4
        let inside : String.Pos.Raw := ⟨start + w⟩
        (recordAfter (start + w) sz0 (rd.run ictx pmctx tks (s0.setPos inside)),
         recordAfter (start + w) sz0 (rd.run ictx pmctx tks (cached.setPos inside)))
      else ("-", "-")
    let out := [c1, c2, peek, c3, c4a, c4b, c5a, c5b, c6a, c6b, c7a, c7b]
    IO.println ("@@CACHE\t" ++ toString i ++ "\t" ++ "\t".intercalate out)

def bit (b : Bool) : String := if b then "1" else "0"

/-- `isWhitespace isDigit isAlpha isIdFirst isIdRest isLetterLike isSubScriptAlnum
isIdBeginEscape isIdEndEscape isQuotableCharDefault` of each code point. -/
def classProbe (cases : List (Nat × Nat)) : IO Unit :=
  for (i, cp) in cases do
    let c := Char.ofNat cp
    IO.println s!"@@CLASS\t{i}\t{bit c.isWhitespace}{bit c.isDigit}{bit c.isAlpha}{bit (isIdFirst c)}{bit (isIdRest c)}{bit (isLetterLike c)}{bit (isSubScriptAlnum c)}{bit (isIdBeginEscape c)}{bit (isIdEndEscape c)}{bit (isQuotableCharDefault c)}"
