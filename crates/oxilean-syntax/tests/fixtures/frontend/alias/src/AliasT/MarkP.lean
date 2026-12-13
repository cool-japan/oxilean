module
public import Lean
public section
open Lean Parser
def w11myp : Parser := Lean.Parser.symbol "w11m"
meta def w11mym : Parser := Lean.Parser.symbol "w11n"
end
