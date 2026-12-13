-- W11 S4n entry 4 for importers: a module that declares an instance of AndThen Parser
import Lean
open Lean Parser
instance myAndThenI : AndThen Parser := ⟨fun p q => Lean.Parser.andthen p (Lean.Parser.andthen (symbol "zz") (q ()))⟩
