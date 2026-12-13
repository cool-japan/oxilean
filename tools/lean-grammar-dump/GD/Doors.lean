/-
GD.Doors: the door table of the toolchain (`doors.tsv`, design W11 user code D1.3).

Which toolchain constructs make Lean run compiled code that is not the toolchain's own, computed
from the compiled IR of the imported environment (`--import Lean,Lake`):

* the SEEDS are the evaluation primitives (hand file `--seeds`, one line each with its source
  line): every IR declaration whose extern symbol is a seed symbol, and every IR declaration of the
  family (same base, see `baseOf`; closed terms excluded) of a seed constant. Completeness: every extern symbol of the
  environment that starts with `lean_eval`, `lean_run`, `lean_load` or `lean_dynlib`, and every
  `@[export]` symbol with those prefixes, must be a seed or an `exclude` line of the seed file,
  otherwise the run fails (exit 4);
* the CALL GRAPH has one node per IR declaration (fdecl or extern) and these edges:
  - IR references: `fap c`, `pap c` in a body;
  - extern -> export: an IR `extern` with a `standard` symbol S -> the constant whose `@[export]`
    symbol is S;
  - `@[implemented_by t]` on c: c -> t;
  - kind-name literals: a declaration whose body builds a `Name` equal to a key of a keyed table
    (`Lean.Name.mkStr1..8` over string literals, `Lean.Name.mkStr`, `Lean.Name.str._override`,
    through the `_closed` constants that hold such values) -> every entry (elaborator, macro, ...)
    of that key in every keyed table;
  - refs: a `builtin_initialize`/`initialize` constant r -> its initializer function, and r -> every
    IO-unit initializer w (`[builtin_init]`/`[init]` without a target) whose IR family references
    r, EXCEPT when r is a keyed table (type `Lean.KeyedDeclsAttribute _`): THE CUT. Those writers
    are the `addBuiltin` registrations of builtin elaborators, macros, delaborators, ...; their
    readers (`elabTerm`, `evalTactic`, `elabCommand`, `expandMacroImpl?`, ...) reach the tables
    only through the table constants, so no reader reaches an elaborator through a table;
* the SITES are the callers of seed nodes; each site's root must be classified in the hand file
  `--sites` as R (evaluates a constant a registration recorded), C (evaluates code built from the
  command), T (a transparent wrapper: its callers are sites in turn), or P (loads native code given
  by the run's options, premise P0). An unclassified site is reported and counts as C;
* OUTPUT (`--out`, sorted, stable):
    kind <K> C <site>        a key K of a keyed table one of whose entries reaches a C site
                             (`<site>` = the C site's root) or the run-time parser
                             (`any-kind:<root>`);
    kind <K> C <site> <cond> a carrier kind: C only when the named condition holds on the node
                             (`optconfig-native`, `quot-parser-decl`; legend in doors.sites.tsv);
    attr <A> R <site>        a registered attribute whose implementation's declaration (`ref`)
                             reaches an R site (`R undecided`: an R site is reachable only
                             without a bound and no hand row decides it; `R-if-simproc`: a
                             hand row, R only for a tagged simproc declaration);
    attr <A> N <how>         a registered toolchain attribute that is NOT R, so that a reader can
                             tell it from a name that is no toolchain attribute at all:
                             `attrnot:<source lines>`, the ONLY form (round six, part three: a
                             hand row of `--sites`, written after reading the registration; an
                             attribute whose computed reach finds no evaluation site is
                             `R undecided` without such a row, ATTR-UNDECIDED-NO-REACH, because
                             the state route is bounded; checked: ERROR ATTR-N-WITHOUT-HAND);
                             every toolchain attribute has exactly one `attr` row and at most
                             one hand attr / attrnot row (checked: ERROR ATTR-ROW-COUNT);
    site <S> R <by> <time>   an R site (or an RA site that also evaluates a constant named by
                             data) from its `rsite` hand row: what names the constant it
                             evaluates and when it runs; every R / RA site has exactly one
                             rsite row or a computed attr row (checked: ERROR RSITE-MISSING /
                             RSITE-COUNT);
    reg <F> <field> <time>   a registration function (found by the program: a toolchain function
                             with a function-typed argument or a structure argument with
                             function-typed fields, whose IR family writes a builtin `IO.Ref`)
                             and when Lean runs that field (hand file `--regs`; `any` when the
                             hand file does not list it);
  and a side report (`--report`) with the counts, the witness path of every row, the extern
  review list and the unclassified sites.
-/
import GD.DoorsAttrs
open Lean Lean.IR

namespace GD.Doors

/-- The stages, in order (round six: split along the tool's own stages; output unchanged). -/
unsafe def runUnsafe (cfg : Cfg) : IO UInt32 := do
  let s ← stageGraph cfg
  let s ← stageRegs cfg s
  let s ← stageValue cfg s
  let s ← stageSites cfg s
  stageAttrs cfg s

@[implemented_by runUnsafe]
opaque run (cfg : Cfg) : IO UInt32

end GD.Doors
