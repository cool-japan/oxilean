-- The prelude oracle (src/verdict/prelude_types.rs): prints, for EVERY constant of OxiLean's
-- prelude, Lean's declaration of the same name, one line per name:
--   name<TAB>kind<TAB>type<TAB>value<TAB>protected
-- kind is axiom / def / thm / opaque / quot / induct / ctor / rec, or `missing` when Lean has no
-- constant of that name (then the type column holds the alias targets of the name, Lean's
-- `getAliases`, and the value column is `-`); value is the canonical tree of a definition's
-- value, `-` for every other kind; protected is `protected` when Lean's name resolution skips
-- the constant for an atomic name through a namespace (`isProtected`), `-` otherwise. Run through ~/work/oxilean-corpus/bin/lean-guarded.sh
-- (toolchain only, no Mathlib); its output, below the two comment lines, is
-- data/prelude_types.txt.
--
-- The grammar is the one of `canonical` in src/verdict/prelude_types.rs:
--   (S l) sort, #n bound variable, (C c l…) constant, (A f a) application,
--   (L k ty body) / (P k ty body) fun / forall with binder kind d / i / s / c,
--   (Z ty value body) let, (N n) / (T "s") literals, (J S i e) projection.
-- Levels: parameters renamed by position (u0, u1, …); the sorted atoms `base+k` of the `max`,
-- the largest offset per base, `0` dropped below an atom with an offset at least as large.
--
-- The `names` string is the list the test `names_of_the_dump_are_current` of
-- tests/prelude_types.rs writes when the prelude changed.
import Lean
open Lean

def binderKind : BinderInfo → String
  | .default => "d"
  | .implicit => "i"
  | .strictImplicit => "s"
  | .instImplicit => "c"

mutual
partial def atoms (ps : List Name) (k : Nat) : Level → Array (String × Nat)
  | .zero => #[("0", k)]
  | .succ l => atoms ps (k + 1) l
  | .max a b => atoms ps k a ++ atoms ps k b
  | .imax a b => #[(s!"(imax {lvl ps a} {lvl ps b})", k)]
  | .param n => #[((match ps.idxOf? n with | some i => s!"u{i}" | none => s!"?{n}"), k)]
  | .mvar _ => #[("?m", k)]

partial def lvl (ps : List Name) (l : Level) : String := Id.run do
  let parts := atoms ps 0 l
  let mut best : Array (String × Nat) := #[]
  for (b, k) in parts do
    match best.findIdx? (·.1 == b) with
    | some i => best := best.set! i (b, max k best[i]!.2)
    | none => best := best.push (b, k)
  if best.size > 1 then
    match best.find? (·.1 == "0") with
    | some (_, z) =>
      if best.any (fun (b, k) => b != "0" && k ≥ z) then
        best := best.filter (·.1 != "0")
    | none => pure ()
  let sorted := best.qsort (fun x y => x.1 < y.1)
  let shown := sorted.toList.map (fun (b, k) => if k == 0 then b else s!"{b}+{k}")
  match shown with
  | [one] => one
  | _ => "(max " ++ " ".intercalate shown ++ ")"
end

partial def tree (ps : List Name) : Expr → String
  | .bvar n => s!"#{n}"
  | .sort l => s!"(S {lvl ps l})"
  | .const n ls => "(C " ++ " ".intercalate (n.toString (escape := false) :: ls.map (lvl ps)) ++ ")"
  | .app f a => s!"(A {tree ps f} {tree ps a})"
  | .lam _ t b bi => s!"(L {binderKind bi} {tree ps t} {tree ps b})"
  | .forallE _ t b bi => s!"(P {binderKind bi} {tree ps t} {tree ps b})"
  | .letE _ t v b _ => s!"(Z {tree ps t} {tree ps v} {tree ps b})"
  | .lit (.natVal n) => s!"(N {n})"
  | .lit (.strVal s) => s!"(T {s.quote})"
  | .mdata _ e => tree ps e
  | .proj s i e => s!"(J {s.toString (escape := false)} {i} {tree ps e})"
  | .fvar _ => "(F ?)"
  | .mvar _ => "(M ?)"

def names : String := "
And
And.intro
And.left
And.rec
And.right
Bool
Bool.false
Bool.rec
Bool.true
Char
Char.ofNat
Classical.choice
Decidable
Decidable.isFalse
Decidable.isTrue
DecidableEq
Empty
Empty.rec
Eq
Eq.rec
Eq.refl
Eq.subst
Eq.symm
Eq.trans
Exists
Exists.intro
Exists.rec
False
False.elim
False.rec
Iff
Iff.intro
Iff.mp
Iff.mpr
Iff.rec
Lean.Name
Lean.Name.anonymous
Lean.Name.num
Lean.Name.rec
Lean.Name.str
List
List.cons
List.nil
List.rec
Nat
Nat.add
Nat.beq
Nat.ble
Nat.blt
Nat.div
Nat.gcd
Nat.land
Nat.log2
Nat.lor
Nat.mod
Nat.mul
Nat.pow
Nat.rec
Nat.shiftLeft
Nat.shiftRight
Nat.sub
Nat.succ
Nat.xor
Nat.zero
Ne
Ne.symm
Nonempty
Nonempty.intro
Nonempty.rec
Not
Or
Or.elim
Or.inl
Or.inr
Or.rec
Prod
Prod.mk
Prod.rec
Quot
Quot.ind
Quot.lift
Quot.mk
String
String.append
String.length
String.mk
True
True.intro
True.rec
Unit
Unit.unit
absurd
congr
congrArg
propext
rfl
sorryAx
trivial
"

def kindOf : ConstantInfo → String
  | .axiomInfo _ => "axiom"
  | .defnInfo _ => "def"
  | .thmInfo _ => "thm"
  | .opaqueInfo _ => "opaque"
  | .quotInfo _ => "quot"
  | .inductInfo _ => "induct"
  | .ctorInfo _ => "ctor"
  | .recInfo _ => "rec"

#eval show CoreM Unit from do
  let env ← getEnv
  for line in names.splitOn "\n" do
    if line.isEmpty then continue
    let n := line.toName
    match env.find? n with
    | some ci =>
      let v := match ci with
        | .defnInfo d => tree ci.levelParams d.value
        | _ => "-"
      let p := if isProtected env n then "protected" else "-"
      IO.println s!"{line}\t{kindOf ci}\t{tree ci.levelParams ci.type}\t{v}\t{p}"
    | none =>
      let al := (getAliases env n false).map (·.toString (escape := false))
      IO.println s!"{line}\tmissing\t{" ".intercalate al}\t-\t-"
