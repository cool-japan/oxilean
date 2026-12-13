import Uc.Inert
/-! Step S4j: a real gap after an assumed one. The imported attribute's code is user code
(assumed under the opt-in); then the file's own command elaborator runs on `as_e`, whose effect
the port does not follow: that gap is not user code in force but a command the port does not
follow, and it wins. -/
@[uc_inert] def f := 1
elab "as_e" : command => pure ()
as_e
def h := f
