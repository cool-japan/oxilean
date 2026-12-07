/-
LP.Common: what the probe's modes share (the probe shares no code with the dump tool, `Main.lean`
and `LD/*`): canonical name texts, file writing, the `MetaM` runner, the extension registry, and the
structural hash of expressions and constants (RECORDS.md section 10).
-/
import Lean
open Lean Meta

namespace LP

/-- The canonical text of a name (see the module doc). -/
def nameKey (n : Name) : String :=
  (Json.arr (n.components.toArray.map fun c => match c with
    | .num _ i => toJson i
    | .str _ s => Json.str s
    | .anonymous => Json.null)).compress

/-- The name a canonical text (`nameKey`) stands for. -/
def nameOfKey (l : String) : Name :=
  match Json.parse l with
  | .ok (.arr cs) => cs.foldl (init := Name.anonymous) fun n c =>
    match c with
    | .str s => n.str s
    | .num k => n.num k.mantissa.toNat
    | _ => n
  | _ => l.toName

def writeLines (path : System.FilePath) (lines : Array String) : IO Unit := do
  if let some d := path.parent then IO.FS.createDirAll d
  let tmp : System.FilePath := path.toString ++ s!".tmp{← IO.Process.getPID}"
  IO.FS.writeFile tmp ("\n".intercalate lines.toList ++ (if lines.isEmpty then "" else "\n"))
  IO.FS.rename tmp path

def kindStr : ConstantInfo → String
  | .axiomInfo _ => "axiom"
  | .defnInfo _ => "defn"
  | .thmInfo _ => "thm"
  | .opaqueInfo _ => "opaque"
  | .quotInfo _ => "quot"
  | .inductInfo _ => "induct"
  | .ctorInfo _ => "ctor"
  | .recInfo _ => "rec"

def safetyStr : DefinitionSafety → String
  | .safe => "safe"
  | .unsafe => "unsafe"
  | .partial => "partial"

/-- Run a `MetaM` action over `env` (the same pattern as `tools/lean-grammar-dump/GD/Env.lean`,
`runMeta`; written again here so the probe shares no code with any dump tool). -/
def runMeta (env : Environment) (x : MetaM α) : IO α := do
  let mut opts : Options := Options.empty
  opts := opts.set `maxHeartbeats (0 : Nat)
  let ctx : Elab.Command.Context := {
    fileName := "<libraryprobe>", fileMap := default, snap? := none, cancelTk? := none }
  let st := Elab.Command.mkState env {} opts
  match ← (EIO.toIO' <| ((Elab.Command.liftTermElabM x) ctx).run st) with
  | .ok (a, _) => pure a
  | .error e => throw (IO.userError s!"MetaM failed: {← e.toMessageData.toString}")

/-- Every registered persistent extension, by name (registry order). -/
unsafe def allExtsUnsafe : IO (Array (PersistentEnvExtension EnvExtensionEntry EnvExtensionEntry EnvExtensionState)) :=
  persistentEnvExtensionsRef.get

@[implemented_by allExtsUnsafe]
opaque allExts : IO (Array (PersistentEnvExtension EnvExtensionEntry EnvExtensionEntry EnvExtensionState))

/-- The number of entries extension `ext` stores for module `i` (at the level the environment was
imported with: `getModuleEntries`' default reads `env.base.private.extensions`, which holds the
loaded part's entries). -/
unsafe def moduleEntryCountUnsafe (ext : PersistentEnvExtension EnvExtensionEntry EnvExtensionEntry EnvExtensionState)
    (env : Environment) (i : Nat) (level : OLeanLevel) : Nat :=
  (ext.getModuleEntries env i (level := level)).size

/-- At `.server` the entries of the `.olean.server` parts are read (`getModuleEntries`'s `level`,
`Lean/Environment.lean:2011-2017`); at the other levels the loaded part's. -/
@[implemented_by moduleEntryCountUnsafe]
opaque moduleEntryCount (ext : PersistentEnvExtension EnvExtensionEntry EnvExtensionEntry EnvExtensionState)
    (env : Environment) (i : Nat) (level : OLeanLevel) : Nat

/-- The level's name in file names. -/
def levelName : OLeanLevel → String
  | .private => "private" | .exported => "exported" | .server => "server"


/-! ## Structural hashes of every constant (gatekeeper GK-2)

Copied from the verifier's own probe (`vprobe hash`, verifier ecp-e0-v-real, `VProbe.lean`), which
shares no code with the dump tool. One line per constant of the environment: the hashes of its
type, value and other fields at three strengths: full (what `Expr.equal` distinguishes: binder
names, binder infos, `mdata` data as `reprStr`, `letE` `nondep`, literals), without binder names
(`nn`), and without binder names and binder infos (`nnbi`). The hash is defined in RECORDS.md
section 10; `gates/check_const_hash.py` recomputes it from an export file and the Rust gate of
`oxilean-library` from the cache. -/

namespace H

def prime : UInt64 := 0x100000001b3
def mix (h x : UInt64) : UInt64 := let h := (h ^^^ x) * prime; h ^^^ (h >>> 29)
def mixs (tag : UInt64) (xs : List UInt64) : UInt64 := xs.foldl mix tag
def hstr (s : String) : UInt64 := s.toUTF8.foldl (fun h b => (h ^^^ b.toUInt64) * prime) 0xcbf29ce484222325
def hbool (b : Bool) : UInt64 := if b then 1 else 0

partial def hname : Name → UInt64
  | .anonymous => 1
  | .str p s => mixs 2 [hname p, hstr s]
  | .num p i => mixs 3 [hname p, i.toUInt64]

partial def hlevel : Level → UInt64
  | .zero => 11
  | .succ l => mixs 12 [hlevel l]
  | .max a b => mixs 13 [hlevel a, hlevel b]
  | .imax a b => mixs 14 [hlevel a, hlevel b]
  | .param n => mixs 15 [hname n]
  | .mvar _ => 16

def bic : BinderInfo → UInt64
  | .default => 0 | .implicit => 1 | .strictImplicit => 2 | .instImplicit => 3

def hkv (kvs : KVMap) : UInt64 :=
  mixs 40 (kvs.entries.map fun (k, v) => mixs 41 [hstr k.toString, hstr (reprStr v)])

def hnames (ns : List Name) : UInt64 := mixs 61 (ns.map hname)

abbrev Memo := Std.HashMap USize (UInt64 × UInt64 × UInt64)

/-- (full, no-binder-names, no-names-no-binderinfo) hash of an expression, memoized by pointer. -/
unsafe def hexprU (e : Expr) : StateM Memo (UInt64 × UInt64 × UInt64) := do
  let p := ptrAddrUnsafe e
  if let some h := (← get)[p]? then return h
  let h : UInt64 × UInt64 × UInt64 ← match e with
    | .bvar i => let x := mixs 21 [i.toUInt64]; pure (x, x, x)
    | .fvar _ | .mvar _ => pure (99, 99, 99)
    | .sort l => let x := mixs 22 [hlevel l]; pure (x, x, x)
    | .const n us => let x := mixs 23 ([hname n] ++ us.map hlevel); pure (x, x, x)
    | .app f a => do
      let (f1, f2, f3) ← hexprU f; let (a1, a2, a3) ← hexprU a
      pure (mixs 24 [f1, a1], mixs 24 [f2, a2], mixs 24 [f3, a3])
    | .lam n d b bi => do
      let (d1, d2, d3) ← hexprU d; let (b1, b2, b3) ← hexprU b
      pure (mixs 25 [hname n, d1, b1, bic bi], mixs 25 [0, d2, b2, bic bi], mixs 25 [0, d3, b3, 0])
    | .forallE n d b bi => do
      let (d1, d2, d3) ← hexprU d; let (b1, b2, b3) ← hexprU b
      pure (mixs 26 [hname n, d1, b1, bic bi], mixs 26 [0, d2, b2, bic bi], mixs 26 [0, d3, b3, 0])
    | .letE n t v b nd => do
      let (t1, t2, t3) ← hexprU t; let (v1, v2, v3) ← hexprU v; let (b1, b2, b3) ← hexprU b
      pure (mixs 27 [hname n, t1, v1, b1, hbool nd], mixs 27 [0, t2, v2, b2, hbool nd], mixs 27 [0, t3, v3, b3, hbool nd])
    | .lit (.natVal n) => let x := mixs 28 [hstr (toString n)]; pure (x, x, x)
    | .lit (.strVal s) => let x := mixs 29 [hstr s]; pure (x, x, x)
    | .mdata d x => do
      let (x1, x2, x3) ← hexprU x
      let k := hkv d
      pure (mixs 30 [k, x1], mixs 30 [k, x2], mixs 30 [k, x3])
    | .proj s i x => do
      let (x1, x2, x3) ← hexprU x
      pure (mixs 31 [hname s, i.toUInt64, x1], mixs 31 [hname s, i.toUInt64, x2], mixs 31 [hname s, i.toUInt64, x3])
  modify (·.insert p h)
  return h

@[implemented_by hexprU]
opaque hexpr (e : Expr) : StateM Memo (UInt64 × UInt64 × UInt64)

def hex (x : UInt64) : String :=
  let s := String.ofList (Nat.toDigits 16 x.toNat)
  "".pushn '0' (16 - s.length) ++ s

def hintsH : ReducibilityHints → UInt64
  | .opaque => 1 | .abbrev => 2 | .regular h => mixs 3 [h.toUInt64]

def safetyH : DefinitionSafety → UInt64
  | .unsafe => 0 | .safe => 1 | .partial => 2

def quotH : QuotKind → UInt64
  | .type => 0 | .ctor => 1 | .lift => 2 | .ind => 3

/-- One output line for a constant. -/
def constLine (ci : ConstantInfo) : String := Id.run do
  let m : Memo := {}
  let ((t1, t2, t3), m) := (hexpr ci.type).run m
  let (v, m) := match ci with
    | .defnInfo d => (hexpr d.value).run m
    | .thmInfo d => (hexpr d.value).run m
    | .opaqueInfo d => (hexpr d.value).run m
    | _ => ((0, 0, 0), m)
  let (v1, v2, v3) := v
  let (r1, r2, r3) := match ci with
    | .defnInfo d => let x := mixs 60 [hintsH d.hints, safetyH d.safety, hnames d.all]; (x, x, x)
    | .thmInfo d => let x := mixs 62 [hnames d.all]; (x, x, x)
    | .opaqueInfo d => let x := mixs 63 [hbool d.isUnsafe, hnames d.all]; (x, x, x)
    | .axiomInfo d => let x := mixs 64 [hbool d.isUnsafe]; (x, x, x)
    | .quotInfo d => let x := mixs 65 [quotH d.kind]; (x, x, x)
    | .inductInfo d =>
      let x := mixs 66 [d.numParams.toUInt64, d.numIndices.toUInt64, hnames d.all, hnames d.ctors,
        d.numNested.toUInt64, hbool d.isRec, hbool d.isUnsafe, hbool d.isReflexive]; (x, x, x)
    | .ctorInfo d =>
      let x := mixs 67 [hname d.induct, d.cidx.toUInt64, d.numParams.toUInt64, d.numFields.toUInt64, hbool d.isUnsafe]; (x, x, x)
    | .recInfo d => Id.run do
      let mut mm := m
      let mut rs1 : List UInt64 := []
      let mut rs2 : List UInt64 := []
      let mut rs3 : List UInt64 := []
      for r in d.rules do
        let ((a, b, c), mm') := (hexpr r.rhs).run mm
        mm := mm'
        rs1 := rs1 ++ [mixs 70 [hname r.ctor, r.nfields.toUInt64, a]]
        rs2 := rs2 ++ [mixs 70 [hname r.ctor, r.nfields.toUInt64, b]]
        rs3 := rs3 ++ [mixs 70 [hname r.ctor, r.nfields.toUInt64, c]]
      let f (rs : List UInt64) := mixs 68 [hnames d.all, d.numParams.toUInt64, d.numIndices.toUInt64,
        d.numMotives.toUInt64, d.numMinors.toUInt64, mixs 69 rs, hbool d.k, hbool d.isUnsafe]
      return (f rs1, f rs2, f rs3)
  let lps := mixs 50 (ci.levelParams.map hname)
  return s!"{hex (hname ci.name)}\t{kindStr ci}\t{hex lps}\t{hex t1}\t{hex v1}\t{hex r1}\t{hex t2}\t{hex v2}\t{hex r2}\t{hex t3}\t{hex v3}\t{hex r3}\t{(toString ci.name).replace "\t" " "}"


/-- One line per constant of `env` (sorted), `hashMode` of vprobe. -/
def hashLines (env : Environment) : Array String := Id.run do
  let mut lines : Array String := #[]
  for (_, ci) in env.constants.map₁.toArray do
    lines := lines.push (constLine ci)
  return lines.qsort (· < ·)

end H

end LP
