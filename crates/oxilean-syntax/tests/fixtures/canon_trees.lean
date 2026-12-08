/-
The canonical trees of our own inputs from real Lean (toolchain only; 43 inputs written by
Verifier 3 of W8). Run: lean canon_trees.lean (through lean-guarded.sh); the output is
canon_trees_fixture.out, replayed by `canon_trees_agree_with_real_lean` in tests/canon_lean.rs. Prints, per input i (0-based):
  T <i> <j> <hex canonical tree of command j>   (printer copied from gold-tools-v2/Main.lean canonGo, no elision)
  K <i> <j> <structural kind>                    every non-null node kind, pre-order
  I <i> <j> <hex rawVal> <structural val>        every identifier, pre-order
  E <i> <j> <hex message>                        parse messages
-/
import Lean
open Lean Parser Elab Command

notation "⟪" x "⟫" => x
syntax "foo[" term "]" : term
macro_rules | `(foo[$x]) => `($x)
infixl:65 " +' " => HAdd.hAdd
local notation:65 a " ⊕⊕ " b => a + b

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
def isQuotKind (k : Name) : Bool :=
  match k with
  | .str _ s => (s.toLower.splitOn "quot").length > 1
  | _ => false
def quoteAtom (acc : String) (s : String) : String := Id.run do
  let mut a := acc.push '"'
  for c in s.toList do
    if c == '\\' then a := a ++ "\\\\"
    else if c == '"' then a := a ++ "\\\""
    else a := a.push c
  a.push '"'
def identText (raw : Substring.Raw) (v : Name) : String :=
  let s := raw.toString
  if s.isEmpty then toString v else s
partial def canonGo (acc : String) : Syntax → String
  | .missing => acc ++ "<missing>"
  | .atom _ v => quoteAtom acc v
  | .ident _ raw v _ => acc ++ identText raw v
  | .node _ k args =>
      if k == nullKind then Id.run do
        let mut a := acc.push '['
        let mut first := true
        for c in args do
          if !first then a := a.push ' '
          first := false
          a := canonGo a c
        a.push ']'
      else Id.run do
        let mut a := acc ++ "(" ++ toString k
        for c in args do
          a := canonGo (a.push ' ') c
        a.push ')'
partial def walk (i j : Nat) : Syntax → IO Unit
  | .node _ k args => do
      if k != nullKind then IO.println s!"K\t{i}\t{j}\t{enc k}"
      for c in args do walk i j c
  | .ident _ raw v _ => IO.println s!"I\t{i}\t{j}\t{hex raw.toString}\t{enc v}"
  | _ => pure ()

def inputs : List String := [
  "def «a b» := 1",
  "def «x.y».z := 2",
  "def a.«b c».d : Nat := 1",
  "theorem «exists» : True := trivial",
  "def «def».«end» := 0",
  "#check Nat.«succ»",
  "#check a.«b».c",
  "#check «a.b»",
  "#check x₁ + α + 𝔽",
  "#check ⟪1⟫",
  "#check foo[1]",
  "#check 1 + 2",
  "#check 1 ⊕⊕ 2",
  "#check f anonymous",
  "#check (x)",
  "#check f (anonymous) [anonymous]",
  "#check _root_.Nat.succ",
  "#check @id",
  "#check (.succ)",
  "#check h.1.2",
  "#check ((((((((((((((((((((((((((((((1))))))))))))))))))))))))))))))",
  "#check [[[[[[[[[[[[[[[[[[[[1]]]]]]]]]]]]]]]]]]]]",
  "#check fun a => fun b => fun c => fun d => fun e => fun f => fun g => fun h => a",
  "#check \"a\\\"b\\\\c\"",
  "#check '\\\"'",
  "#check '\\\\'",
  "#check s!\"a{1}\\\"b\"",
  "#check r#\"a\"b\"#",
  "#check `a.«b c»",
  "#check ``Nat",
  "/-- doc with \"quotes\" and \\ backslash -/ def q := 1",
  "#check `(1 + $(x))",
  "#check `(tactic| simp [foo])",
  "example : True := by simp only [«exists»]; trivial",
  "def f :=",
  "#check 0x1F + 1.5e3 + 2.",
  "#check «»",
  "#check x.«1»",
  "set_option pp.all true in #check 1",
  "#check ∀ x : Nat, ∃ y, x = y",
  "open Nat in #check succ",
  "#check (· + 1)",
  "#check ‹Nat›"
]

#eval show CommandElabM Unit from do
  let env ← getEnv
  let opts ← getOptions
  let mut i := 0
  for inp in inputs do
    let ictx := mkInputContext inp "<input>"
    let pmctx : ParserModuleContext := { env := env, options := opts }
    let mut mps : ModuleParserState := {}
    let mut msgs : MessageLog := {}
    let mut j := 0
    repeat
      let (stx, mps', msgs') := parseCommand ictx pmctx mps msgs
      mps := mps'; msgs := msgs'
      if stx.getKind == ``Lean.Parser.Command.eoi || j > 20 then break
      IO.println s!"T\t{i}\t{j}\t{hex (canonGo "" stx)}"
      walk i j stx
      j := j + 1
    for m in msgs.toList do
      IO.println s!"E\t{i}\t{j}\t{hex (← m.data.toString)}"
    i := i + 1
