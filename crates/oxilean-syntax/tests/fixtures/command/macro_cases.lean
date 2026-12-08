/-
Fixture generator for `crates/oxilean-syntax/tests/command_macro_lean.rs` (task 4.2).

Run with Lean v4.37.0-rc1 (toolchain only) and keep the data lines:
  lean command/macro_cases.lean | grep -E '^[HNCPKE]\t' > command/macro_cases.out

Each case is one syntax-defining command (`macro`, `elab`, `notation`, the mixfix commands,
`binder_predicate`) elaborated by `#w42 "<id>" <command>`, which prints:
  H <enc main module>
  N <id> <enc current namespace>
  C <id> <tree of the command as Lean parsed it>
  P <id> <enc declaration> <0 leading | 1 trailing> <JSON of the evaluated ParserDescr>
  K <id> <enc declaration> <enc category>     (the categories whose kinds hold the declaration)
  E <id> <number of error messages the command logged>
The tree encoding is the one of `tests/fixtures/syntax_fixture.lean`; names are encoded as there
(`-` anonymous, else components `s<hex>`/`n<decimal>` joined by `/`). The JSON of a description
is the grammar dump's (`tools/lean-grammar-dump`, `GD.Walk.descrJson` and `GD.Walk.jname`).

The cases settle what `expandMacroArg` (`Lean/Elab/MacroArgUtil.lean`) does with unnamed
arguments (the `group` wrap, the `optional`/`many`/`sepBy` patterns with one or two items,
`withPosition`, `unicode`, `&"…"`, `interpolatedStr`), the macro expansion of an argument before
the kind name is made, the precedence arithmetic of the mixfix commands, and the name, the
attribute kind and the category of each command.
-/
import Lean
open Lean Elab Command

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

def encInfo : SourceInfo → String
  | .original l p t e =>
    s!"o{l.startPos.byteIdx},{l.stopPos.byteIdx},{p.byteIdx},{t.startPos.byteIdx},{t.stopPos.byteIdx},{e.byteIdx}"
  | .synthetic p e c => s!"s{p.byteIdx},{e.byteIdx},{if c then 1 else 0}"
  | .none => "n"

partial def encStx : Syntax → String
  | .missing => "M"
  | .node i k args =>
    s!"N{encInfo i}:{enc k}:{args.size}" ++ String.join (args.toList.map fun a => " " ++ encStx a)
  | .atom i v => s!"A{encInfo i}:{hex v}"
  | .ident i raw v _ => s!"I{encInfo i}:{hex raw.toString}:{enc v}"

/-- `GD.Walk.fromDisplay` of the grammar dump tool. -/
partial def fromDisplay (text : String) : Name :=
  if text == "[anonymous]" then .anonymous else go text.toList .anonymous
where
  go (rest : List Char) (acc : Name) : Name :=
    let escaped : Option (List Char × List Char) :=
      match rest with
      | '«' :: body =>
        match body.idxOf? '»' with
        | some i =>
          let after := body.drop (i + 1)
          if after.isEmpty || after.head? == some '.' then some (body.take i, after) else none
        | none => none
      | _ => none
    let (acc, rest) := match escaped with
      | some (inner, after) => (Name.mkStr acc (String.ofList inner), after)
      | none =>
        let part := rest.takeWhile (· != '.')
        let after := rest.drop part.length
        if !part.isEmpty && part.all Char.isDigit then
          (Name.mkNum acc (String.ofList part).toNat!, after)
        else (Name.mkStr acc (String.ofList part), after)
    match rest with
    | '.' :: after => go after acc
    | _ => acc

/-- `GD.Walk.jname` of the grammar dump tool. -/
def jname (n : Name) : Json :=
  let text := toString n
  if fromDisplay text == n then Json.str text
  else Json.arr (n.components.toArray.map fun c => match c with
    | .num _ i => toJson i
    | .str _ s => Json.str s
    | .anonymous => Json.null)

def jstr (s : String) : Json := Json.str s

/-- `GD.Walk.descrJson` of the grammar dump tool (without its work queue). -/
partial def descrJson (d : ParserDescr) : Json :=
  match d with
  | .const n => Json.mkObj [("c", jstr "const"), ("alias", jname n)]
  | .unary n p => Json.mkObj [("c", jstr "unary"), ("alias", jname n), ("p", descrJson p)]
  | .binary n p q =>
    Json.mkObj [("c", jstr "binary"), ("alias", jname n), ("p", descrJson p), ("q", descrJson q)]
  | .node k prec p =>
    Json.mkObj [("c", jstr "node"), ("kind", jname k), ("prec", toJson prec), ("p", descrJson p)]
  | .trailingNode k prec lhsPrec p =>
    Json.mkObj [("c", jstr "trailingNode"), ("kind", jname k), ("prec", toJson prec),
      ("lhsPrec", toJson lhsPrec), ("p", descrJson p)]
  | .symbol v => Json.mkObj [("c", jstr "symbol"), ("val", jstr v)]
  | .nonReservedSymbol v inc =>
    Json.mkObj [("c", jstr "nonReservedSymbol"), ("val", jstr v), ("includeIdent", toJson inc)]
  | .unicodeSymbol v a pres =>
    Json.mkObj [("c", jstr "unicodeSymbol"), ("val", jstr v), ("ascii", jstr a),
      ("preserveForPP", toJson pres)]
  | .cat n prec => Json.mkObj [("c", jstr "cat"), ("cat", jname n), ("prec", toJson prec)]
  | .parser n => Json.mkObj [("c", jstr "parser"), ("decl", jname n)]
  | .nodeWithAntiquot nm k p =>
    Json.mkObj [("c", jstr "nodeWithAntiquot"), ("name", jstr nm), ("kind", jname k),
      ("p", descrJson p)]
  | .sepBy p sep psep trail =>
    Json.mkObj [("c", jstr "sepBy"), ("p", descrJson p), ("sep", jstr sep),
      ("psep", descrJson psep), ("allowTrailingSep", toJson trail)]
  | .sepBy1 p sep psep trail =>
    Json.mkObj [("c", jstr "sepBy1"), ("p", descrJson p), ("sep", jstr sep),
      ("psep", descrJson psep), ("allowTrailingSep", toJson trail)]

elab "#w42_header" : command => do
  IO.println s!"H\t{enc (← getEnv).mainModule}"

elab "#w42 " id:str c:command : command => do
  let id := id.getString
  IO.println s!"N\t{id}\t{enc (← getCurrNamespace)}"
  IO.println s!"C\t{id}\t{encStx c}"
  let before := (← getEnv).constants.map₂
  let errorsBefore := (← get).messages.toList.filter (·.severity == .error) |>.length
  elabCommand c
  let env ← getEnv
  let mut news : Array Name := #[]
  for (n, _) in env.constants.map₂.toList do
    unless before.contains n do news := news.push n
  news := news.qsort (fun a b => toString a < toString b)
  for n in news do
    let some ci := env.find? n | continue
    let trailing ← match ci.type with
      | .const ``Lean.ParserDescr _ => pure (some false)
      | .const ``Lean.TrailingParserDescr _ => pure (some true)
      | _ => pure none
    let some trailing := trailing | continue
    let ty := if trailing then ``TrailingParserDescr else ``ParserDescr
    let d ← liftTermElabM (unsafe (evalConstCheck ParserDescr ty n : TermElabM ParserDescr))
    IO.println s!"P\t{id}\t{enc n}\t{if trailing then 1 else 0}\t{(descrJson d).compress}"
    let cats := (Parser.parserExtension.getState env).categories
    for (cat, pc) in cats.toList do
      if pc.kinds.contains n then
        IO.println s!"K\t{id}\t{enc n}\t{enc cat}"
  let errorsAfter := (← get).messages.toList.filter (·.severity == .error) |>.length
  IO.println s!"E\t{id}\t{errorsAfter - errorsBefore}"

#w42_header

namespace W

-- `macro`: unnamed arguments of each shape `mkSyntaxAndPat` distinguishes.
#w42 "m01" macro "w01" ("(" term ")") : term => `(1)
#w42 "m02" macro "w02" x:("(" term ")") : term => `(1)
#w42 "m03" macro "w03" optional("a") : term => `(1)
#w42 "m04" macro "w04" optional("b" term) : term => `(1)
#w42 "m05" macro "w05" unicode(" ≼ ", " <<= ") : term => `(1)
#w42 "m06" macro "w06" withPosition(term) : term => `(1)
#w42 "m07" macro "w07" withPosition("c" term) : term => `(1)
#w42 "m08" macro "w08" &"w08b" : term => `(1)
#w42 "m09" macro "w09" interpolatedStr(term) : term => `(1)
#w42 "m10" macro "w10" term,* : term => `(1)
#w42 "m11" macro "w11" x:term,* : term => `(1)
#w42 "m12" macro "w12" ("d" term)? : term => `(1)
#w42 "m13" macro "w13" many1("e") sepBy(term, ";") : term => `(1)
#w42 "m14" macro "w14" x:term:max ppSpace y:ident : term => `(1)
#w42 "m15" macro "w15" x:(ppSpace term) : term => `(1)
#w42 "m16" macro "w16" x:(ppSpace ppSpace) : term => `(1)
#w42 "m17" macro:max (name := w17n) (priority := high) "w17" x:term : term => `(1)
#w42 "m18" macro "w01" ("(" term ")") : term => `(1)
#w42 "m19" local macro "w19" x:term : term => `(1)
#w42 "m20" scoped macro "w20" x:term : term => `(1)
#w42 "m21" macro "w21" x:w21foo : term => `(1)
#w42 "m22" macro x:term " w22 " y:term : term => `(1)
#w42 "m23" macro "w23" !"z" term : term => `(1)
#w42 "m24" macro "w24" ppSpace : term => `(1)
#w42 "m25" macro "w25" many("f" term) : term => `(1)
#w42 "m26" macro "w26" x:many("g" term) : term => `(1)
#w42 "m27" macro (priority := default + 1) "w27" "h" ("i" <|> "j") : tactic => `(tactic| skip)
#w42 "m28" macro "w28" x:term,+,? : term => `(1)
#w42 "m29" macro "w29" sepBy1("k" term, ",", ", ", allowTrailingSep) : term => `(1)

-- `elab`.
#w42 "e01" elab "w40" x:term : term => return mkConst ``Nat
#w42 "e02" elab "w41" x:term : term <= ty => return mkConst ``Nat
#w42 "e03" elab "w42" : tactic => pure ()
#w42 "e04" elab:arg "w43" ("l" term)? : command => pure ()

-- `notation`.
#w42 "n01" notation "w50" x => x
#w42 "n02" notation:65 x:66 " +++ " y:65 => x + y
#w42 "n03" notation:max "w51(" x:max ")" => x
#w42 "n04" notation x " ≺≺ " y => x + y
#w42 "n05" notation "w52" unicode(" ≪ ", " <<< ") x => x
#w42 "n06" local notation "w53" => 1
#w42 "n07" scoped notation (name := w54n) (priority := low) "w54" => 1
#w42 "n08" notation "w55" x:arg y:(lead+1) => x
#w42 "n09" notation "w50" x => x
#w42 "n10" notation "w56" unicode(" ⋘ ", " <<<< ", preserveForPP) x => x

-- the mixfix commands.
#w42 "x01" infixl:65 " +l+ " => Nat.add
#w42 "x02" infixr:max " +r+ " => Nat.add
#w42 "x03" infix:(arg-1) " +i+ " => Nat.add
#w42 "x04" prefix:100 "w60" => Nat.succ
#w42 "x05" postfix:max "w61" => Nat.succ
#w42 "x06" local infixl:65 (name := w62n) (priority := mid) " +q+ " => Nat.add
#w42 "x07" scoped infixr:67 unicode(" ⊕⊕ ", " +o+ ") => Nat.add

-- `binder_predicate`.
#w42 "b01" binder_predicate x " ≪≫ " y:term => `($x = $y)
#w42 "b02" local binder_predicate (name := w70n) x " w70 " y:term => `($x = $y)
#w42 "b03" scoped binder_predicate x " w71 " => `($x = $x)

end W

-- the same text as `m01` outside the namespace: no name conflict.
#w42 "m30" macro "w01" ("(" term ")") : term => `(1)
