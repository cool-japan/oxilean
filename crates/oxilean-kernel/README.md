# oxilean-kernel

[![Crates.io](https://img.shields.io/crates/v/oxilean-kernel.svg)](https://crates.io/crates/oxilean-kernel)
[![Docs.rs](https://docs.rs/oxilean-kernel/badge.svg)](https://docs.rs/oxilean-kernel)

> **The Trusted Computing Base (TCB) of OxiLean**

The kernel is the core responsible for type checking in the Calculus of Inductive Constructions (CiC). Only code in this crate needs to be trusted for logical soundness; what checks an export file also trusts its reader, `oxilean-export`.

> **Security.** Versions up to 0.1.7 accept wrong declarations. Use 0.1.8 or later; the faults are
> listed under *Security* for 0.1.8 in the
> [changelog](https://github.com/cool-japan/oxilean/blob/master/CHANGELOG.md).

## Design Principles

- **Zero external dependencies** -- only `std` is used
- **No `unsafe` code** -- enforced by `#![forbid(unsafe_code)]`
- **134,422 SLOC** -- comprehensive implementation (1,000 source files under `src/`; tokei, 2026-12-31)
- **3,976 tests passing** -- comprehensive coverage (2 more, ignored: the hash-vector gates `g_hash_prim` and `g_hash_ids` against values Lean computed, `tests/lean_hash_vectors.rs`)
- **WASM-compatible** -- no system calls
- **MSRV 1.89**

```toml
[dependencies]
oxilean-kernel = "0.2.0"
```

### Cargo features

| Feature | Default | Effect |
|---------|---------|--------|
| `term-depth` | off | Track the depth of every shared subterm (four extra bytes each) so that `fuel::set_term_depth_limit` can report a term too deep for the caller's stack as a resource limit instead of overflowing it. `oxilean-verify-wasm` turns it on for `wasm32`. |
| `profile-unfold` | off | Count, per declaration, the constants the reducer and the def-eq checker unfold and the recursors they step, and print the largest counts to stderr for a declaration that used at least `profile::REPORT_MIN_FUEL` units of fuel. A diagnostic; it changes no verdict. |

### Resource limits (`fuel`)

`fuel::set_reduction_nesting_limit` / `reduction_nesting_limit` bound how many
reductions may nest inside one another; `fuel::set_term_depth_limit` /
`term_depth_limit` / `term_depth_limit_hit` bound term depth (needs the
`term-depth` feature to be enforced). `fuel::set_budget` bounds the work of one
declaration and `deadline::set_deadline` its time.

Nothing is accepted on a spent budget: with the fuel used up, the deadline
passed or a term over the depth limit, `check`, `check_constant_info`,
`check_declaration`, `inductive::lean::add_inductive`, `quot_constants` and the
family derivation return an error. A caller that finds `fuel::is_spent()` after an
error reports a resource limit, whatever the error says. A caller that checks
several declarations calls `set_budget` before each (also when it sets only a
term-depth limit, whose latch nothing else clears) and, where it uses a deadline,
`set_deadline` too: `set_budget` does not clear an expired deadline. A failure
after `fuel::reduction_limit_hit()` is a resource
limit too: the reducer stopped a reduction at one of its own caps. So is one
after `fuel::literal_size_limit_hit()`: `Nat.pow` or `Nat.shiftLeft` of two
literals was left stuck because its result has more than 2^24 bits
(`bignat::MAX_RESULT_BITS`); Lean's kernel computes results of up to 128 MiB.

Nor is anything accepted over an environment that could not read one of its
constants (`KernelEnv::storage_failure`, a library's damaged or vanished cache
file): `check`, `add_inductive` and `quot_constants` then return the cause, for
this declaration and every later one (`env::refuse_storage_failure`). An
in-memory `Environment` has no such state.

## Module Overview

| Module | Status | Description |
|--------|--------|-------------|
| `arena.rs` | Implemented | Typed arena allocator with `Idx<T>` index type |
| `name.rs` | Implemented | Hierarchical names (`Nat.add.comm`) with `name!` macro |
| `level.rs` | Implemented | Universe levels (`Zero`, `Succ`, `Max`, `IMax`, `Param`) |
| `expr.rs` | Implemented | Core expression type (11 variants) |
| `subst.rs` | Implemented | Substitution: `instantiate`, `abstract`, `lift_bvars` |
| `reduce.rs` | Implemented | WHNF reduction (beta, delta, zeta, iota, projection, quotient) |
| `infer.rs` | Implemented | Type inference for all `Expr` forms |
| `def_eq.rs` | Implemented | Definitional equality with proof irrelevance |
| `check.rs` | Implemented | Declaration checking (Axiom, Definition, Theorem, Opaque); `check::check` checks one declaration against a `&dyn KernelEnv` without adding it |
| `inductive.rs` | Implemented | Inductive types, positivity check, recursor generation (the legacy derivation, `inductive/derive.rs`) |
| `inductive::lean` | Implemented | Port of Lean 4.37's `add_inductive` (`src/kernel/inductive.cpp`, nested inductives included): checks a declaration and constructs its recursors as Lean's kernel does |
| `env.rs` | Implemented | Global environment (declaration storage); `env::lookup`: the traits `KernelEnv` / `KernelEnvMut` the checker reads and extends an environment through, `Checked`, `Extending` |
| `env::quot_lean` | Implemented | Port of Lean's `add_quot` (`src/kernel/quot.cpp`) |
| `lean_hash` | Implemented | Lean 4.37's runtime hash functions (`mixHash`, `String.hash`, `Name.hash`, `Level.data`, `Literal.hash`, `Expr.data`, the derived `Hashable` of the id types) |
| `whnf.rs` | Implemented | Weak head normal form evaluation |
| `quot.rs` | Implemented | Quotient type support (the legacy builder of the builtin environment) |
| `builtin.rs` | Implemented | Built-in constant definitions and operations |

### Two recursor derivations

The kernel holds two derivations of an inductive declaration's recursors:

- **Lean's**, `inductive::lean::add_inductive` with `env::quot_lean::add_quot_lean`: a port of Lean 4.37's
  `inductive.cpp` and `quot.cpp`. Its recursors are equal to Lean's under `Expr.equal` (binder names and
  infos included) on all 616 recursors of `Init`, 461 of `Std` and the four quotient primitives. The replay
  of `oxilean-export` (and so `oxilean-verify` and the cache build of `oxilean-library`) uses it, with
  `check::check` for the other declarations and `KernelEnvMut::add_checked` to insert.
- **The legacy derivation**, `inductive/derive.rs` (`add_inductive_family`, `check_and_derive_family`,
  `InductiveSpec`), used by `check_constant_info` / `check_declaration` and the builtin environment
  (`Bool` with Lean's constructor order, `false` first), and so by `oxilean-elab` and the crates above it.

Both are kept; the choice per caller is recorded in the workspace (`CHANGELOG.md`, 0.2.0).

## Core Types

### `Arena<T>` & `Idx<T>`

Typed arena allocator. All expression nodes are allocated contiguously for cache-friendly traversal. `Idx<T>` is a `u32`-based index with zero-cost `PhantomData` typing.

```rust
let mut arena = Arena::new();
let idx: Idx<MyType> = arena.alloc(value);
let val: &MyType = arena.get(idx);
```

### `Name`

Hierarchical names representing identifiers like `Nat.add.comm`. `Name` is an
interned `Arc` newtype with a structural hash and Lean's `Name.hash` stored at
construction (`Name::lean_hash`); match on it through `Name::view()`:

```rust
enum NameView<'a> {
    Anonymous,
    Str(&'a Name, &'a str),
    Num(&'a Name, u64),
}
// Convenience macro:
let n = name!("Nat", "add", "comm");  // -> Nat.add.comm
```

### `Level`

Universe levels for the sort hierarchy `Prop : Type 0 : Type 1 : ...`. Like
`Name`, `Level` is an `Arc` newtype with a stored structural hash and the hash of
Lean's `Level.data` (`Level::lean_hash`); match on it through `Level::view()`:

```rust
enum LevelView<'a> {
    Zero,                          // 0 (Prop)
    Succ(&'a Level),               // u + 1
    Max(&'a Level, &'a Level),     // max(u, v)
    IMax(&'a Level, &'a Level),    // imax(u, v) = 0 if v=0, else max(u,v)
    Param(&'a Name),               // universe parameter
    MVar(LevelMVarId),             // universe metavariable (unification)
}
```

### `Expr`

The core expression type -- all terms in the type theory:

| Variant | Description | Example |
|---------|-------------|---------|
| `BVar(u32)` | Bound variable (de Bruijn index) | `#0`, `#1` |
| `FVar(FVarId)` | Free variable (unique ID) | `x`, `alpha` |
| `Sort(Level)` | Universe sort | `Prop`, `Type u` |
| `Const(Name, Vec<Level>)` | Named constant | `Nat.add.{u}` |
| `App(Node, Node)` | Application | `f a` |
| `Lam(BinderInfo, Name, Node, Node)` | Lambda | `fun (x : T), body` |
| `Pi(BinderInfo, Name, Node, Node)` | Pi / forall | `Pi (x : T), body` |
| `Let(Name, Node, Node, Node)` | Let binding | `let x : T := v in body` |
| `Lit(Literal)` | Literal | `42`, `"hello"` |
| `Proj(Name, u32, Node)` | Projection | `s.1` |

Child edges are `Node` — a transparent wrapper over a shared (`Arc`) allocation
that caches each subterm's `looseBVarRange`, rebuild-cost (saturating at
`expr::REBUILD_COST_MAX`), structural hash, and Lean's `Expr.data` words (the
32-bit `Expr.hash` and `approxDepth`: `Node::lean_hash`, `Node::approx_depth`,
`Node::lean_data`), so `clone` is an O(1) refcount bump, hashing a term is O(1),
and a substitution can skip an untouched subtree in O(1). `Name`, `Level`,
`Node` and `Expr` are `Send + Sync`. `Node` `Deref`s to `Expr`, so pattern matching is unchanged. Build one
with `Node::new(expr)`; identity is `Node::ptr_eq` / `Node::as_ptr` (the
0.1.3 `Node::rc()` is gone).

### Performance and checking (0.1.4)

- `instantiate`, `lift`, `abstract` and universe instantiation walk terms as
  they are shared: a shared subterm is rebuilt once per walk, not once per path.
- Type inference remembers what it has typed (a type-inference cache), and
  definitional equality tries congruence first (`f a ≡ f b`) before unfolding.
- The legacy derivation elaborates nested inductives to mutual inductives
  (`verify_nested_bundle`) when the family has no parameters and is nested
  through a container that is not part of a mutual block; any other nested
  inductive is refused there as `UnsupportedNestedInductive`, and
  `add_inductive_family` takes no nested inductive. The port of Lean's
  `add_inductive` (`inductive::lean`) takes nested inductives with parameters
  too, and is what the export replay uses. Measured on Lean's own exports: the
  616 recursors of `Init` and 461 of `Std`, the Mathlib slice 4.37, and the
  three shapes the legacy path rejects (C25, C28 and C29 of `TODO_VERIFY.md`,
  fixtures `NestedShapes.*`); the legacy path still rejects those three.
- `check_constant_info` checks that a constant's terms are closed.

## Usage

```rust
use oxilean_kernel::{Name, Level, Expr, BinderInfo, Node, name};

// Create Prop (Sort 0)
let prop = Expr::Sort(Level::zero());

// Create Type 0 (Sort 1)
let type0 = Expr::Sort(Level::succ(Level::zero()));

// Create identity function type: Pi (alpha : Type 0), alpha -> alpha
let alpha = Name::str("alpha");
let id_type = Expr::Pi(
    BinderInfo::Implicit,
    alpha.clone(),
    Node::new(type0),
    Node::new(Expr::Pi(
        BinderInfo::Default,
        Name::anonymous(),
        Node::new(Expr::BVar(0)),
        Node::new(Expr::BVar(1)),
    )),
);
```

## Testing

```bash
cargo test -p oxilean-kernel
cargo test -p oxilean-kernel -- --nocapture  # verbose
# Lean's hash values (gate G-HASH-PRIM): the vector files of `librarydump hash-vectors`
OXILEAN_HASH_VECTORS=… OXILEAN_HASH_ID_VECTORS=… cargo test --release -p oxilean-kernel --test lean_hash_vectors -- --ignored
```

`tests/lean_recursors.rs` holds the port's recursors for small declarations to the terms Lean's kernel makes,
and `tests/k_target.rs` holds their `k` flag to Lean's `init_K_target` (a one-field `Prop` structure is not a K
target); the whole of `Init` and `Std` is held to Lean's records by `oxilean-export`'s `g11_terms` gate.

## License

Copyright COOLJAPAN OU (Team KitaSan). Apache-2.0 -- See [LICENSE](../../LICENSE) for details.
