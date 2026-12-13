-- W11 S4n (instance 3): a parser definition with a parser attribute in doubt for a section variable whose body the port's evaluator rejects
import Lean
open Lean Parser

-- `p` is a section variable that the body names: Lean's definition takes it as a binder, so
-- `fooV : Parser → Parser` is no parser and the `term_parser` attribute fails. The port's
-- evaluator rejects the body (it does not resolve `p` as a parser); the definition is in doubt
-- (channel N) and it carries a parser attribute: the gap at the definition (E1), the wide side
-- of a state Lean leaves unchanged.
variable (p : Parser)
@[term_parser] def fooV := leading_parser "fooV " >> p
#check fooV abc
