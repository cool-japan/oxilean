#!/usr/bin/env bash
# Copyright 2026 COOLJAPAN OU (Team KitaSan). Apache-2.0.
#
# regen-corpus.sh — reproduce the oxilean-verify NDJSON corpus with the pinned
# Lean toolchain's own exporter.
#
# Since Lean v4.37 the exporter is part of Lean: the toolchain ships
# bin/leanexport (sources src/LeanExport*.lean of the Lean repository), which
# writes the lean4export NDJSON format 3.1.0. Nothing is cloned or built: the
# script only runs that binary, one Lean environment per process.
#
# The pins below MUST match the reader's (oxilean_export::LEAN_VERSION /
# LEAN_GITHASH / EXPORTER_VERSION / NDJSON_FORMAT_VERSION; LEAN4EXPORT_COMMIT
# is LEAN_GITHASH) and the ones every oxilean-verify report records. The
# script checks the toolchain against them before exporting anything.
#
# What it does:
#   1. checks that $OXILEAN_LEAN_SYSROOT/bin/leanexport writes the pinned
#      header (a one-constant export),
#   2. exports Lean core Init into $OUT_DIR: Init.ndjson (every non-internal
#      constant in scope, LeanExport's default) and Init.mdata.ndjson (the same
#      with --export-mdata),
#   3. exports the small single-declaration files (Nat.add_succ, Nat, List,
#      Prod.mk, Quot.lift) into $OUT_DIR,
#   4. with MATHLIB4_ROOT set (a Mathlib checkout built with this toolchain),
#      exports the Mathlib slice: the non-internal declarations of the Order,
#      Data, Logic, Algebra, GroupTheory and Control modules that
#      Mathlib.GroupTheory.Congruence.Defs imports, with their dependencies,
#   5. writes $OUT_DIR/MANIFEST.tsv (sha256, lines, bytes) and
#      $OUT_DIR/README.md with the pins and the repro commands.
#
# It never writes into tests/fixtures/lean4export/: the committed fixtures were
# written by the previous pin (the external lean4export at 3de59f10, Lean
# v4.32.0-rc1; Nat.add_succ.ndjson is lean4export's own format-3.0.0 example)
# and the tests pin them as they are.
#
# The full safe name list of Init with mdata (the elaborator-core library
# export, 68,748 constants) is written by tools/lean-library-dump (run.sh
# dump), not by this script: LeanExport takes its constant list on the command
# line, which that list does not fit.
#
# Usage:
#   scripts/regen-corpus.sh [--skip-init] [--skip-small] [--resume]
#
#   --resume   keep every export file that a previous run of the same OUT_DIR finished (each file
#              is written to <name>.tmp and renamed when its process exits 0, so an existing file
#              is complete); the header probe, the manifest and the README are always redone
#
# Environment:
#   OXILEAN_LEAN_SYSROOT   required: the pinned toolchain (holds bin/leanexport,
#                          bin/lean, lib/lean)
#   OXILEAN_LEAN_GUARD     optional: a command that runs ONE Lean process under
#                          a memory watchdog, called as
#                          `$OXILEAN_LEAN_GUARD <limit_mb> <command> [args…]`
#                          (unset: the command runs directly)
#   OXILEAN_LEAN_LIMIT_MB  memory limit per process (default 8000)
#   OUT_DIR                required: the output directory (outside the repository)
#   MATHLIB4_ROOT          optional: a Mathlib checkout built with the toolchain
set -euo pipefail

# --- PINS (keep in lockstep with crates/oxilean-export/src/header.rs) --------
LEAN_TOOLCHAIN="leanprover/lean4:v4.37.0-rc1"
LEAN_VERSION="4.37.0-rc1"
LEAN_GITHASH="0b77e12952ad39077d80d8bd6b66d601f225c321"
EXPORTER_NAME="lean4export"
EXPORTER_VERSION="3.1.0"
NDJSON_FORMAT_VERSION="3.1.0"

: "${OXILEAN_LEAN_SYSROOT:?set OXILEAN_LEAN_SYSROOT to the pinned Lean toolchain ($LEAN_TOOLCHAIN)}"
: "${OUT_DIR:?set OUT_DIR to the output directory (outside the repository)}"
LIMIT="${OXILEAN_LEAN_LIMIT_MB:-8000}"
EXPORTER="$OXILEAN_LEAN_SYSROOT/bin/leanexport"
[[ -x "$EXPORTER" ]] || { echo "FATAL: $EXPORTER missing (not a v4.37+ toolchain?)" >&2; exit 2; }
# `findSysroot` runs `lean --print-prefix`: the toolchain's lean comes first.
export PATH="$OXILEAN_LEAN_SYSROOT/bin:$PATH"

SKIP_INIT=0
SKIP_SMALL=0
RESUME=0
while [[ $# -gt 0 ]]; do
    case "$1" in
        --skip-init)  SKIP_INIT=1; shift ;;
        --skip-small) SKIP_SMALL=1; shift ;;
        --resume)     RESUME=1; shift ;;
        -h|--help)
            sed -n '2,64p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'
            exit 0 ;;
        *) echo "unknown argument: $1" >&2; exit 2 ;;
    esac
done

# guarded <command…>: one Lean process, under the guard when one is set.
guarded() {
    if [[ -n "${OXILEAN_LEAN_GUARD:-}" ]]; then
        "$OXILEAN_LEAN_GUARD" "$LIMIT" "$@"
    else
        "$@"
    fi
}

mkdir -p "$OUT_DIR"
echo "== regen-corpus =="
echo "  Lean toolchain : $LEAN_TOOLCHAIN ($LEAN_GITHASH)"
echo "  exporter       : $EXPORTER ($EXPORTER_NAME $EXPORTER_VERSION)"
echo "  NDJSON format  : $NDJSON_FORMAT_VERSION"
echo "  output dir     : $OUT_DIR"
echo

# --- 1. the toolchain writes the pinned header --------------------------------
probe="$OUT_DIR/.header-probe.ndjson"
guarded "$EXPORTER" Init -- Nat.zero > "$probe"
want="{\"meta\":{\"exporter\":{\"name\":\"$EXPORTER_NAME\",\"version\":\"$EXPORTER_VERSION\"},\"format\":{\"version\":\"$NDJSON_FORMAT_VERSION\"},\"lean\":{\"githash\":\"$LEAN_GITHASH\",\"version\":\"$LEAN_VERSION\"}}}"
got="$(head -n 1 "$probe")"
rm -f "$probe"
if [[ "$got" != "$want" ]]; then
    echo "FATAL: the toolchain's exporter does not write the pinned header" >&2
    echo "  want: $want" >&2
    echo "  got:  $got" >&2
    exit 2
fi
echo "-- header matches the pins"

# export <out_name> <import> [extra options…] [-- constants…]
export_one() {
    local out="$1" mod="$2"; shift 2
    if [[ "$RESUME" == "1" && -f "$OUT_DIR/$out" ]]; then
        echo "-- keep $out (finished by an earlier run)"
        return 0
    fi
    echo "-- export $out ($mod ${1:-} … $# arguments)"
    guarded "$EXPORTER" "$mod" "$@" > "$OUT_DIR/$out.tmp"
    mv "$OUT_DIR/$out.tmp" "$OUT_DIR/$out"
}

# --- 2. Lean core Init ---------------------------------------------------------
if [[ "$SKIP_INIT" == "0" ]]; then
    export_one "Init.ndjson"       Init
    export_one "Init.mdata.ndjson" Init --export-mdata
fi

# --- 3. single-declaration exports --------------------------------------------
if [[ "$SKIP_SMALL" == "0" ]]; then
    export_one "Nat.add_succ.ndjson" Init -- Nat.add_succ
    export_one "Nat.ndjson"          Init -- Nat
    export_one "List.ndjson"         Init -- List
    export_one "Prod.mk.ndjson"      Init -- Prod.mk
    export_one "Quot.lift.ndjson"    Init -- Quot.lift
fi

# --- 4. the Mathlib slice ------------------------------------------------------
if [[ -n "${MATHLIB4_ROOT:-}" ]]; then
    lp="$MATHLIB4_ROOT/.lake/build/lib/lean"
    for p in "$MATHLIB4_ROOT"/.lake/packages/*; do
        [[ -d "$p/.lake/build/lib/lean" ]] && lp="$lp:$p/.lake/build/lib/lean"
    done
    lister="$OUT_DIR/ListSlice.lean"
    cat > "$lister" <<'LEAN'
import Lean
open Lean

/-- The non-internal declarations of the `Order`, `Data`, `Logic`, `Algebra`, `GroupTheory` and
`Control` modules of Mathlib that the root module imports, one per line. -/
def main (args : List String) : IO Unit := do
  let root := args.headD "Mathlib.GroupTheory.Congruence.Defs"
  initSearchPath (← findSysroot)
  let env ← importModules #[{ module := root.toName }] {}
  let prefixes := [`Mathlib.Order, `Mathlib.Data, `Mathlib.Logic, `Mathlib.Algebra,
    `Mathlib.GroupTheory, `Mathlib.Control]
  for (c, _) in env.constants.toList do
    if c.isInternal then continue
    let some idx := env.getModuleIdxFor? c | continue
    let some m := env.header.moduleNames[idx.toNat]? | continue
    if prefixes.any (·.isPrefixOf m) then IO.println c
LEAN
    if [[ "$RESUME" == "1" && -f "$OUT_DIR/mathlib-slice.names.txt" ]]; then
        echo "-- keep mathlib-slice.names.txt (finished by an earlier run)"
    else
        echo "-- listing the Mathlib slice"
        LEAN_PATH="$lp" guarded "$OXILEAN_LEAN_SYSROOT/bin/lean" --run "$lister" > "$OUT_DIR/mathlib-slice.names.txt.tmp"
        mv "$OUT_DIR/mathlib-slice.names.txt.tmp" "$OUT_DIR/mathlib-slice.names.txt"
    fi
    echo "   $(wc -l < "$OUT_DIR/mathlib-slice.names.txt" | tr -d ' ') names"
    # shellcheck disable=SC2046 # one argument per name, by design
    LEAN_PATH="$lp" export_one "mathlib-slice.ndjson" Mathlib.GroupTheory.Congruence.Defs \
        -- $(cat "$OUT_DIR/mathlib-slice.names.txt")
fi

# --- 5. manifest and README ----------------------------------------------------
( cd "$OUT_DIR"
  printf 'path\tsha256\tlines\tbytes\n'
  for f in *.ndjson mathlib-slice.names.txt; do
      [[ -f "$f" ]] || continue
      printf '%s\t%s\t%s\t%s\n' "$f" "$(shasum -a 256 "$f" | cut -d' ' -f1)" \
          "$(wc -l < "$f" | tr -d ' ')" "$(wc -c < "$f" | tr -d ' ')"
  done ) > "$OUT_DIR/MANIFEST.tsv"

cat > "$OUT_DIR/README.md" <<EOF
# oxilean-verify corpus (Lean $LEAN_VERSION)

Regenerated by \`scripts/regen-corpus.sh\` in the oxilean repository.

## Pins

- **Lean toolchain:** $LEAN_TOOLCHAIN (githash $LEAN_GITHASH)
- **Exporter:** the toolchain's bin/leanexport ($EXPORTER_NAME $EXPORTER_VERSION)
- **Format version:** NDJSON v$NDJSON_FORMAT_VERSION
- **Generated:** $(date +%Y-%m-%d)

## Verify

The exporter shares expressions by \`Expr.eqv\`, so a file of this corpus is
verified with \`oxilean-verify --limits corpus --sharing eqv <file>\` (the
records of the constants the kernel makes itself are then compared up to
binder names and infos, as Lean's own replay compares them; \`eqv\` is also
the default; \`--sharing equal\` is for library dumps of this workspace's
dump tool).

## Repro

\`\`\`
OXILEAN_LEAN_SYSROOT=<toolchain> OUT_DIR=<dir> scripts/regen-corpus.sh
OXILEAN_LEAN_SYSROOT=<toolchain> OUT_DIR=<dir> MATHLIB4_ROOT=<mathlib> scripts/regen-corpus.sh --skip-init --skip-small
\`\`\`

Checksums are in MANIFEST.tsv. The committed fixtures under
tests/fixtures/lean4export/ come from the previous pin and are not written here.
EOF

echo
echo "== regen-corpus done =="
ls -la "$OUT_DIR"/*.ndjson 2>/dev/null || true
