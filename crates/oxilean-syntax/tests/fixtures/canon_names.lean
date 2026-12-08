/-
Name oracle for `crates/oxilean-syntax/tests/canon_lean.rs` (track `canon`).

Run with Lean v4.37.0-rc1 as a program:
  lean --run canon_names.lean <input file>
It reads the input file line by line and prints one line per input line:

  input  K <name>        output  K <name> <hex toString>
  input  I <hex text>    output  I <hex text> <status> <name or -> <hex toString val or ->

`K`: `Name.toString` (with escaping) of the name given in structural form; checks that the
Rust `Display` of the names the canonical reader builds for node kinds is Lean's `toString`.

`I`: Lean's own identifier reader `identFn` (`Lean/Parser/Basic.lean`) run on the text with an
empty token table. Status `ok`: the whole text is one identifier, followed by the structural form
of its value `val` and `toString val`; `partial`: an identifier was read but text is left over;
`noident`: the reader produced something else (a literal, a token); `error`: the reader failed.
This is the value an identifier with that raw text has in a syntax tree, which the gold dump does
not show (it prints the raw text).

Structural encoding of a name: `-` for the anonymous name, otherwise the components from the root,
separated by `/`: `s<hex>` for a string component, `n<decimal>` for a numeric one. `<hex>` is the
UTF-8 bytes of a string in lower-case hexadecimal. Fields are separated by a tab.
-/
import Lean
open Lean Parser

def hexDigit (n : Nat) : Char := if n < 10 then Char.ofNat (48 + n) else Char.ofNat (87 + n)

def hex (s : String) : String :=
  s.toUTF8.foldl (fun acc b => (acc.push (hexDigit (b.toNat / 16))).push (hexDigit (b.toNat % 16))) ""

def hexVal (c : Char) : Option Nat :=
  if '0' ≤ c && c ≤ '9' then some (c.toNat - 48)
  else if 'a' ≤ c && c ≤ 'f' then some (c.toNat - 87)
  else none

def unhex (s : String) : Option String := Id.run do
  let cs := s.toList.toArray
  if cs.size % 2 != 0 then return none
  let mut bytes : ByteArray := ByteArray.empty
  for i in [0:cs.size / 2] do
    match hexVal cs[2*i]!, hexVal cs[2*i+1]! with
    | some h, some l => bytes := bytes.push (UInt8.ofNat (16 * h + l))
    | _, _ => return none
  String.fromUTF8? bytes

def enc (n : Name) : String :=
  match n with
  | .anonymous => "-"
  | n => "/".intercalate (n.components.map fun c =>
      match c with
      | .str _ s => "s" ++ hex s
      | .num _ k => "n" ++ toString k
      | .anonymous => "?")

def dec (t : String) : Option Name :=
  if t == "-" then some .anonymous
  else (t.splitOn "/").foldlM (init := Name.anonymous) fun acc part =>
    if part.startsWith "s" then (unhex (part.drop 1).toString).map (Name.str acc ·)
    else if part.startsWith "n" then ((part.drop 1).toString.toNat?).map (Name.num acc ·)
    else none

def readIdent (env : Environment) (t : String) : String :=
  let ictx := mkInputContext t "<ident>"
  let s := identFn.run ictx { env := env, options := {} } {} (mkParserState t)
  if s.hasError then "error\t-\t-"
  else match s.stxStack.back with
    | .ident _ _ v _ =>
      if s.pos == t.rawEndPos then s!"ok\t{enc v}\t{hex (toString v)}" else "partial\t-\t-"
    | _ => "noident\t-\t-"

def main (args : List String) : IO UInt32 := do
  let some path := args.head? | IO.eprintln "usage: lean --run canon_names.lean <input>"; return 2
  let env ← mkEmptyEnvironment
  let lines ← IO.FS.lines path
  let out ← IO.getStdout
  for line in lines do
    match line.splitOn "\t" with
    | ["K", n] =>
      match dec n with
      | some name => out.putStrLn s!"K\t{n}\t{hex (toString name)}"
      | none => IO.eprintln s!"bad name {n}"; return 1
    | ["I", h] =>
      match unhex h with
      | some t => out.putStrLn s!"I\t{h}\t{readIdent env t}"
      | none => IO.eprintln s!"bad hex {h}"; return 1
    | [""] => pure ()
    | _ => IO.eprintln s!"bad line {line}"; return 1
  return 0
