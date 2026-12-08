/-
Fixture generator for `crates/oxilean-syntax/tests/parser_info_lean.rs` (W9, data refresh D1).

Run with Lean v4.37.0-rc1 (`import Lean`, `import Lake`: the environment of the toolchain grammar
dump `core`) and keep everything it prints:
  lean parser_info.lean > parser_info.out
The output is the static information (`Parser.info`) real Lean computes for
* `C`: EVERY constant of the environment whose type is `Lean.Parser.Parser` or
  `Lean.Parser.TrailingParser` (the constants `evalParserConst` evaluates by name), by
  `Environment.evalConst`, sorted by the structural encoding of the name;
* `A`: the hand-written parsers of the toolchain that take arguments (the native table of
  `oxilean_syntax::grammar` writes their information by hand), each applied to one set of
  arguments; the Rust test builds the same arguments from the label (`parser_info_lean.rs`).
The Rust test compiles the same constants from the shipped grammar (`grammar::embedded`) with the
crate's information algebra and compares.

Line format (fields separated by a tab; `<hex>` is the UTF-8 bytes of a string in lower-case
hexadecimal; a list is `<length>;` followed by its comma-separated elements):
  C <name> <first tokens> <collectTokens [] as hex list, Lean's order> <collectKinds {} as hex list of Name.toString, sorted>
  A <label> <first tokens> <tokens> <kinds>
  E <name> <hex of the error of evalConst>
  N <number of C lines> <number of E lines>
with <name> the structural encoding of a name (`s<hex>` / `n<decimal>` components from the root,
separated by `/`) and <first tokens> one of `epsilon`, `unknown`, `tokens:<hex list>`,
`optTokens:<hex list>`.
-/
import Lean
import Lake
open Lean Lean.Parser

def hexDigit (n : Nat) : Char := if n < 10 then Char.ofNat (48 + n) else Char.ofNat (87 + n)

def hex (s : String) : String :=
  s.toUTF8.foldl (fun acc b => (acc.push (hexDigit (b.toNat / 16))).push (hexDigit (b.toNat % 16))) ""

/-- `<length>;<hex>,<hex>,…`: the length makes a list holding the empty string (`symbol ""`)
distinct from the empty list. -/
def hexList (l : List String) : String := toString l.length ++ ";" ++ ",".intercalate (l.map hex)

def encodeName (n : Name) : String :=
  if n.isAnonymous then "-" else
  "/".intercalate (n.components.map fun c => match c with
    | .str _ s => "s" ++ hex s
    | .num _ k => "n" ++ toString k
    | .anonymous => "-")

def firstTokensText : FirstTokens → String
  | .epsilon => "epsilon"
  | .unknown => "unknown"
  | .tokens ts => "tokens:" ++ hexList ts
  | .optTokens ts => "optTokens:" ++ hexList ts

def infoText (p : Parser) : String :=
  let kinds := (p.info.collectKinds {}).toList.map (fun (k, _) => k.toString)
  s!"{firstTokensText p.info.firstTokens}\t{hexList (p.info.collectTokens [])}\t{hexList (kinds.toArray.qsort (· < ·)).toList}"

unsafe def evalUnsafe (α : Type) [Inhabited α] (env : Environment) (n : Name) : Except String α :=
  env.evalConst α {} n (checkMeta := false)

@[implemented_by evalUnsafe]
opaque evalAs (α : Type) [Inhabited α] (env : Environment) (n : Name) : Except String α

#eval show CoreM Unit from do
  let env ← getEnv
  let mut names : Array (String × Name) := #[]
  for (n, ci) in env.constants.toList do
    if ci.isTheorem then continue
    match ci.type with
    | .const c _ =>
      if c == ``Lean.Parser.Parser || c == ``Lean.Parser.TrailingParser then
        names := names.push (encodeName n, n)
    | _ => pure ()
  let mut nc := 0
  let mut ne := 0
  for (k, n) in names.qsort (fun a b => a.1 < b.1) do
    match evalAs Parser env n with
    | .ok p =>
      IO.println s!"C\t{k}\t{infoText p}"
      nc := nc + 1
    | .error e =>
      IO.println s!"E\t{k}\t{hex e}"
      ne := ne + 1
  IO.println s!"N\t{nc}\t{ne}"

/-- One application of a hand-written parser that takes arguments: `A <label> <info>`. -/
def app (label : String) (p : Parser) : IO Unit :=
  IO.println s!"A\t{label}\t{infoText p}"

/-- The name of the private declaration `n` of module `m`: `_private.<m>.0.<n>`. -/
def privName (m n : Name) : Name := Name.appendCore (Name.mkNum (`_private ++ m) 0) n

/-- A private function of the environment, evaluated by name. -/
def priv (α : Type) [Inhabited α] (n : Name) : CoreM α := do
  match evalAs α (← getEnv) n with
  | .ok v => pure v
  | .error e => throwError "cannot evaluate {n}: {e}"

#eval show CoreM Unit from do
  let atomOf ← priv (String → Parser) (privName `Lean.DocString.Syntax `Lean.Doc.Parser.atomOf)
  let charRun ← priv (Char → Parser) (privName `Lean.DocString.Syntax `Lean.Doc.Parser.charRun)
  let onFirstUse ← priv ((Unit → Parser) → Parser) (privName `Lean.DocString.Syntax `Lean.Doc.Parser.onFirstUse)
  let parseFirstMany ← priv (Name → String → (Char → Bool) → (Char → Bool) → Parser)
    (privName `Lean.Data.Html.Syntax `Lean.Html.Syntax.parseFirstMany)
  let arrayCore ← priv (Parser → Parser) (privName `Lake.Toml.Grammar `Lake.Toml.arrayCore)
  let inlineTableCore ← priv (Parser → Parser) (privName `Lake.Toml.Grammar `Lake.Toml.inlineTableCore)
  let keyvalCore ← priv (Parser → Parser) (privName `Lake.Toml.Grammar `Lake.Toml.keyvalCore)
  app "atomOf [" (atomOf "[")
  app "charRun x" (charRun 'x')
  app "onFirstUse symbol a" (onFirstUse fun _ => symbol "a")
  app "parseFirstMany K e" (parseFirstMany `K.k "e" Char.isAlpha Char.isAlpha)
  app "ifVerso symbol a symbol b" (Lean.Doc.Parser.ifVerso (symbol "a") (symbol "b"))
  app "ifVersoModuleDocs symbol a symbol b" (Lean.Doc.Parser.ifVersoModuleDocs (symbol "a") (symbol "b"))
  app "withoutVersoSyntax symbol a" (Lean.Doc.Parser.withoutVersoSyntax (symbol "a"))
  app "Html contentWith skipFn" (Lean.Html.Syntax.contentWith Lake.Toml.skipFn)
  app "Html rawSymbol a" (Lean.Html.Syntax.rawSymbol "a" true ["x"])
  app "Toml atom skipFn skipFn" (Lake.Toml.atom Lake.Toml.skipFn Lake.Toml.skipFn)
  app "Toml chAtom x" (Lake.Toml.chAtom 'x' ["'x'"] Lake.Toml.skipFn)
  app "Toml strAtom ab" (Lake.Toml.strAtom " ab " ["'ab'"] Lake.Toml.skipFn)
  app "Toml lit K skipFn skipFn" (Lake.Toml.lit `K.k Lake.Toml.skipFn Lake.Toml.skipFn)
  app "Toml dynamicNode skipFn" (Lake.Toml.dynamicNode Lake.Toml.skipFn)
  app "Toml epsilon skipFn" (Lake.Toml.epsilon Lake.Toml.skipFn)
  app "Toml trailing skipFn" (Lake.Toml.trailing Lake.Toml.skipFn)
  app "Toml recNode id" (Lake.Toml.recNode id)
  app "Toml skipInsideQuot symbol a" (Lake.Toml.skipInsideQuot (symbol "a"))
  app "Toml arrayCore symbol a" (arrayCore (symbol "a"))
  app "Toml inlineTableCore symbol a" (inlineTableCore (symbol "a"))
  app "Toml keyvalCore symbol a" (keyvalCore (symbol "a"))
