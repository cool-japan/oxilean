import Uc.M
/-! T1 probe: what the importer sees right after the header. -/
open Lean Elab Command Parser
def uctkInit := 1
def uctkImp := 1
-- (1) a token written to builtinTokenTable by an initializer: does `uctkInit` lex as a token?
#check uctkInit
-- (2) a token written by a user extension's addImportedFn
#check uctkImp
-- (3) alias `str` replaced by addImportedFn: does a new `syntax` with `str` take an identifier?
syntax "ucs " str : term
#check ucs abc
#check ucs "abc"
run_cmd do
  let s := parserExtension.getState (← getEnv)
  logInfo m!"tokens: uctkInit {(s.tokens.find? "uctkInit").isSome} uctkImp {(s.tokens.find? "uctkImp").isSome}"
