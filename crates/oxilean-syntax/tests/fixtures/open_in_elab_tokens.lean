import Lean
/-!
W9 instrument 2, K5 (the class-C probes of `t04_scoping`, messages 21, 39 and 41, toolchain only):
which `open … in` forms make a scoped token part of the token table **when the command under
`in` is elaborated** (`#tok` reads `getTokenTable` of the elaboration environment).

Lean v4.37.0-rc1: `Lean.Elab.OpenDecl.elabOpenDecl` (`Lean/Elab/Open.lean`) calls
`activateScoped` for `open N`, `open scoped N` and `open N hiding …`, not for `open N (…)` or
`open N renaming …`; every form resolves `N` with `resolveNamespace`
(`Lean/ResolveName.lean`), which takes at most one namespace from the scope search
(`resolveNamespaceUsingScope?`, innermost first), so inside `namespace S3` with a namespace
`S3.S1`, `open S1` opens `S3.S1` and not `S1` (the linter `linter.ambiguousOpen` says so). At
parse time (`withOpenDeclFnCore`, `Lean/Parser/Extension.lean`) `hiding` activates nothing;
that is `r13_open_hiding.lean`.
-/
open Lean Elab Command in
elab "#tok " l:ident t:str : command => do
  let tt := Lean.Parser.getTokenTable (← getEnv)
  IO.println s!"TOKEN {l.getId} {t.getString} {if (tt.find? t.getString).isSome then "yes" else "no"}"
namespace S1
scoped syntax "scs1" : term
def foo := 1
end S1
#tok c0 "scs1"
open S1 in #tok c1 "scs1"
open scoped S1 in #tok c2 "scs1"
open S1 (foo) in #tok c3 "scs1"
open S1 hiding foo in #tok c4 "scs1"
open S1 renaming foo → foo' in #tok c5 "scs1"
namespace S3
namespace S1
scoped syntax "s3s1" : term
end S1
open S1 in #tok c6 "s3s1"
open S1 in #tok c7 "scs1"
open _root_.S1 in #tok c8 "scs1"
end S3
#tok c9 "scs1"
