import Lean

-- A stand-in for the module that declares the kind the port follows by hand as Batteries'
-- `alias` (step S4f, finding B4): the kind is registered here, as in Batteries.
namespace Batteries.Tactic.Alias
syntax (name := alias) "alias " ident " := " ident : command
end Batteries.Tactic.Alias
