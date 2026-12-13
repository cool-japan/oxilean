-- Two macro entries for one kind, the newer one throwing `unsupportedSyntax`: Lean tries it
-- first (one scope), then runs the older one.
syntax "two_r" : command
macro_rules | `(two_r) => `(syntax (name := kkr) "tokr" : term)
macro_rules | `(two_r) => Lean.Macro.throwUnsupported
two_r
#check tokr
