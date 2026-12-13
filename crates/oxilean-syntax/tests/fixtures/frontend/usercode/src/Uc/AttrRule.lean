import Lean
-- S4l entry 1: a template rule on the toolchain attribute kind `simp` in an imported module.
syntax (name := mycmdR) "my_cmd_kwR" : command
set_option hygiene false in
macro_rules | `(attr| simp) => `(attr| command_elab mycmdR)
