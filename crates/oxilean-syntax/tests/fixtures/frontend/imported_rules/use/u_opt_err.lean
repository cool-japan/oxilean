import Lean
-- `register_option`'s error (`Lean/Data/Options.lean`, lines 251-254): nothing is declared, so
-- the kind of `syntax "zzerr"` is `impRErr.commandZzerr`.
register_option impRErr.commandZzerr : Bool := { defValue := true, deprecation? := none }
namespace impRErr
syntax "zzerr" : command
end impRErr
zzerr
