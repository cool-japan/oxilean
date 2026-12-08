/-
Fixture generator for `crates/oxilean-syntax/tests/command_generated_lean.rs` (task 4.4).

Run with Lean v4.37.0-rc1 (toolchain only) and keep the data lines:
  lean command/generated_cases.lean | grep -E '^[HNCPKE]\t' > command/generated_cases.out

The driver is the one of `macro_cases.lean` (`#w42 "<id>" <command>` prints H, N, C, P, K, E lines).
The cases settle (1) what `syntax (name := _root_.x)` and `macro (name := _root_.x)` inside a
namespace register: the declaration and the node kind (the kind keeps the `_root_` component, the
declaration does not), `local` included; (2) the syntax commands the core macros
`register_simp_attr`, `register_grind_attr` and `register_label_attr` expand to (names, docs, the
name of the simproc attribute from `simpAttrNameToSimprocAttrName`); (3) two commands in a row
whose generated names clash (the second sees the first's declaration).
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

-- (1) `_root_` in an explicit name.
namespace W
#w42 "r01" syntax (name := _root_.rootKind) "w01r" : term
#w42 "r02" macro (name := _root_.rootMacro) "w02r" : term => `(1)
#w42 "r03" local syntax (name := _root_.rootLocal) "w03r" : term
#w42 "r04" syntax (name := sub.inner) "w04r" : term
#w42 "r05" scoped syntax (name := _root_.rootScoped) "w05r" : term
#w42 "r06" syntax (name := _root_.A.B.deep) "w06r" : term
end W
#w42 "r07" syntax (name := _root_.atRoot) "w07r" : term

-- (2) the core macros, each in a namespace of its own (they declare `ext`).
namespace S1
#w42 "s01" register_simp_attr w01s
end S1
namespace S2
#w42 "s02" /-- documented -/ register_simp_attr w02s
end S2
namespace S3
#w42 "s03" register_simp_attr w03a.w03b
end S3
namespace S4
#w42 "s04" register_simp_attr simp
end S4
namespace S5
#w42 "s05" register_simp_attr seval
end S5
namespace S6
#w42 "s06" register_simp_attr W6s.nested_s
end S6
namespace G1
#w42 "g01" register_grind_attr w01g
end G1
namespace G2
#w42 "g02" register_grind_attr w02g.sub
end G2
namespace L1
#w42 "l01" register_label_attr w01l
end L1
namespace L2
#w42 "l02" register_label_attr w02l.sub
end L2

-- (3) two local commands in a row whose names clash: the second sees the first.
namespace C
#w42 "c01" local syntax "x" : term
#w42 "c02" local syntax "X" : term
#w42 "c03" local syntax "x" : term
#w42 "c04" syntax "y" : term
#w42 "c05" syntax "Y" : term
end C
