import Lean
open Lean Parser
def register_parser_aliaz : Nat := 1
namespace Vcd1
def Lean.registerTraceClass (_ : Name) : IO Unit := pure ()
end Vcd1
macro "zzmkcd1" : command => `(initialize Lean.registerTraceClass `zzqcd1)
namespace Vcd1
zzmkcd1
end Vcd1
