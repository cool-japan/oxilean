/-
Fixture generator for `crates/oxilean-syntax/tests/command_parser_lean.rs` (task 4.5).

Run with Lean v4.37.0-rc1 (toolchain only) and keep the data lines:
  lean command/parser_attr_cases.lean | grep -E '^[HDNCRKPWEM]\t' > command/parser_attr_cases.out

`#w45_decls` prints the type constants the cases write (`D`); `#w45 "<id>" <command>`
elaborates the command and prints what it changed:
* `N id ns vars`: the namespace and whether the scope has section variables (1/0);
* `C id tree`: the tree Lean parsed;
* `R id scope cat decl leading prio`: each new global (`g`) or scoped (`s:<ns>`) parser entry of
  the parser extension (`ParserExtension.OLeanEntry.parser`, the entries an `.olean` keeps; a
  `local` entry is not among them);
* `K id cat decl`: each declaration new in the kinds of a category in force
  (`addLeadingParser` / `addTrailingParser` insert the declaration: global, local, and scoped
  when its namespace is active);
* `P id cat side prio n`: the parsing-table entries in force new with that priority
  (`leadingTable`/`leadingParsers` or `trailingTable`/`trailingParsers`, `n` of them);
* `W id decl arity type head`: each new constant whose type is `Parser` or `TrailingParser` after
  `arity` binders: the type constant and the head constant of its value under the binders
  (`withCache` when `leading_parser` cached the parser);
* `E id n`: the number of new errors, `M id hex`: their texts (hexadecimal UTF-8).

The cases settle what the corpus cannot (its 11 parser attributes all have the default priority,
no attribute kind and a `leading_parser` value; its 2 aliases are registered in files that never
use them): the priority of `@[cat_parser prio]` (`Attribute.Builtin.getPrio`), the attribute
kinds `scoped` and `local`, trailing parsers, the definitions the attribute rejects
(`mkParserOfConstant`: the type must be the constant `Parser` or `TrailingParser`), `withCache`
of `leading_parser` (`elabParserMacroAux`: only when the local context holds no variable, section
variables included), and that `initialize register_parser_alias` is not in force in its own file.
-/
import Lean

section driver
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


/-- The head constant of an expression under its lambdas. -/
partial def headUnderLambdas : Expr → String
  | .lam _ _ b _ => headUnderLambdas b
  | .mdata _ e => headUnderLambdas e
  | e => match e.getAppFn.constName? with
    | some n => enc n
    | none => "-"

/-- The number of leading binders of a type and the type after them. -/
partial def forallParts : Expr → Nat × Expr
  | .forallE _ _ b _ => let (n, r) := forallParts b; (n + 1, r)
  | .mdata _ e => forallParts e
  | e => (0, e)

/-- The parsing-table entries of every category in force: (category, side, priority). -/
def tableEntries (st : Parser.ParserExtension.State) : Array (String × String × Nat) := Id.run do
  let mut out := #[]
  for (cat, pc) in st.categories.toList do
    for (_, ps) in pc.tables.leadingTable do
      for (_, prio) in ps do out := out.push (enc cat, "leading", prio)
    for (_, prio) in pc.tables.leadingParsers do out := out.push (enc cat, "leading", prio)
    for (_, ps) in pc.tables.trailingTable do
      for (_, prio) in ps do out := out.push (enc cat, "trailing", prio)
    for (_, prio) in pc.tables.trailingParsers do out := out.push (enc cat, "trailing", prio)
  return out

def countOf (xs : Array (String × String × Nat)) (x : String × String × Nat) : Nat :=
  xs.foldl (fun n y => if y == x then n + 1 else n) 0

elab "#w45_header" : command => do
  IO.println s!"H\t{enc (← getEnv).mainModule}"

/-- `#w45_decls n₁ n₂ …`: the given constants the environment has (`D`): the types the cases
write, which the crate's fixture environment (toolchain parser constants and signatures only)
does not know otherwise. -/
elab "#w45_decls " ns:ident* : command => do
  for n in ns do
    if (← getEnv).contains n.getId then
      IO.println s!"D\t{enc n.getId}"

elab "#w45 " id:str c:command : command => do
  let id := id.getString
  let vars := if (← getScope).varDecls.isEmpty then 0 else 1
  IO.println s!"N\t{id}\t{enc (← getCurrNamespace)}\t{vars}"
  IO.println s!"C\t{id}\t{encStx c}"
  let env0 ← getEnv
  let before := env0.constants.map₂
  let entries0 := (Parser.parserExtension.ext.getState env0).newEntries.length
  let st0 := Parser.parserExtension.getState env0
  let tables0 := tableEntries st0
  let msgs0 := (← get).messages.toList.length
  elabCommand c
  let env ← getEnv
  -- the new global and scoped entries, oldest first
  let all := (Parser.parserExtension.ext.getState env).newEntries
  let fresh := (all.take (all.length - entries0)).reverse
  for e in fresh do
    match e with
    | .global (.parser cat decl leading _ prio) =>
      IO.println s!"R\t{id}\tg\t{enc cat}\t{enc decl}\t{if leading then 1 else 0}\t{prio}"
    | .scoped ns (.parser cat decl leading _ prio) =>
      IO.println s!"R\t{id}\ts:{enc ns}\t{enc cat}\t{enc decl}\t{if leading then 1 else 0}\t{prio}"
    | _ => pure ()
  let st := Parser.parserExtension.getState env
  for (cat, pc) in st.categories.toList do
    let old := st0.categories.find? cat
    let mut news : Array Name := #[]
    for (k, _) in pc.kinds.toList do
      unless old.any (·.kinds.contains k) do news := news.push k
    news := news.qsort (fun a b => toString a < toString b)
    for k in news do
      IO.println s!"K\t{id}\t{enc cat}\t{enc k}"
  let tables := tableEntries st
  let mut seen : Array (String × String × Nat) := #[]
  for x in tables do
    unless seen.contains x do
      seen := seen.push x
      let n := countOf tables x
      let m := countOf tables0 x
      if n > m then
        IO.println s!"P\t{id}\t{x.1}\t{x.2.1}\t{x.2.2}\t{n - m}"
  let mut news : Array Name := #[]
  for (n, _) in env.constants.map₂.toList do
    unless before.contains n do news := news.push n
  news := news.qsort (fun a b => toString a < toString b)
  for n in news do
    let some ci := env.find? n | continue
    let (arity, res) := forallParts ci.type
    let isParser := res.isConstOf ``Lean.Parser.Parser || res.isConstOf ``Lean.Parser.TrailingParser
    unless isParser do continue
    let head := match ci.value? with
      | some v => headUnderLambdas v
      | none => "-"
    IO.println s!"W\t{id}\t{enc n}\t{arity}\t{enc res.constName!}\t{head}"
  let msgs := (← get).messages.toList
  let errs := (msgs.drop msgs0).filter (·.severity == .error)
  IO.println s!"E\t{id}\t{errs.length}"
  for m in errs do
    IO.println s!"M\t{id}\t{hex (← m.data.toString)}"

end driver

#w45_header
#w45_decls Lean.Parser.Parser Lean.Parser.TrailingParser Lean.ParserDescr Lean.TrailingParserDescr Nat

section
open Lean Parser

namespace W45

-- (1) the priority of the attribute
#w45 "a01" @[term_parser] def a01 := leading_parser "w45a01 " >> termParser
#w45 "a02" @[term_parser 500] def a02 := leading_parser "w45a02 " >> termParser
#w45 "a03" @[term_parser high] def a03 := leading_parser "w45a03"
#w45 "a04" @[command_parser 2000] def a04 : Parser := leading_parser "w45a04 " >> ident
#w45 "a05" @[term_parser 0] def a05 := leading_parser "w45a05"
#w45 "a06" @[term_parser 7, command_parser 8] def a06 := leading_parser "w45a06"
#w45 "a07" @[term_parser foo] def a07 := leading_parser "w45a07"
#w45 "a08" @[term_parser default + 1] def a08 := leading_parser "w45a08"
#w45 "a09" @[term_parser high, command_parser foo] def a09 := leading_parser "w45a09"

-- (2) the attribute kinds
#w45 "b01" @[scoped term_parser] def b01 := leading_parser "w45b01"
#w45 "b02" @[local term_parser 300] def b02 := leading_parser "w45b02"
#w45 "b03" @[scoped command_parser 700] def b03 := leading_parser "w45b03 " >> ident

-- (3) trailing parsers
#w45 "c01" @[term_parser] def c01 := trailing_parser " w45c01 " >> termParser
#w45 "c02" @[term_parser 50] def c02 : TrailingParser := trailing_parser:60:70 " w45c02 " >> termParser 61

-- (4) what the attribute rejects
#w45 "d01" @[term_parser] def d01 (n : Nat) : Parser := leading_parser "w45d01 " >> termParser n
#w45 "d02" @[term_parser] def d02 : Nat := 3
#w45 "d03" @[term_parser] def d03 (p : Parser) : Parser := p >> "w45d03"
#w45 "d04" @[term_parser] def d04 : ParserDescr := ParserDescr.symbol "w45d04"
#w45 "d05" @[term_parser] def d05 := 3

-- (5) `withCache`: not with binders, not with section variables
#w45 "f01" def f01 := leading_parser "w45f01"
#w45 "f02" def f02 (p : Parser) : Parser := leading_parser "w45f02 " >> p
section
variable (n : Nat)
#w45 "f03" def f03 := leading_parser "w45f03"
#w45 "f04" @[term_parser] def f04 := leading_parser "w45f04"
end
#w45 "f05" def f05 := leading_parser:60 (withAnonymousAntiquot := false) "w45f05"
#w45 "f06" @[term_parser] abbrev f06 := leading_parser "w45f06"
#w45 "f07" @[term_parser] private def f07 := leading_parser "w45f07"

-- (6) `register_parser_alias`: a module effect for the importers, not in force here (`e01`: the
-- alias name is a string; an identifier is the constant, here an unknown one)
#w45 "e00" def e00 : Parser := leading_parser "w45e00"
#w45 "e01" initialize register_parser_alias w45alias e00
#w45 "e02" syntax "w45e02 " w45alias : term
#w45 "e03" syntax "w45e03 " e00 : term
#w45 "e04" initialize register_parser_alias "w45alias2" e00
#w45 "e05" syntax "w45e05 " w45alias2 : term

end W45

-- (7) `scoped` outside a namespace
#w45 "h01" @[scoped term_parser] def h01 := leading_parser "w45h01"
end
