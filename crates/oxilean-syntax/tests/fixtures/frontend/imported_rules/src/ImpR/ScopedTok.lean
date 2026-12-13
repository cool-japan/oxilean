import Lean

-- A scoped parser of an import (step S4o, entry 3 (a), finding N3 of the S4n check): with
-- `ImpR.OpenRule` imported beside it, an importer's nested `open Foo2` is rewritten by that
-- import's rule, and nothing of the importer generates syntax.
namespace Foo2
scoped syntax "fooTok2" : term
end Foo2
