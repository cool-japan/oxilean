#!/bin/bash
# Reproduces every candidate list of the second corpus (wave E0 step 4a) from files.
# usage: run_gs.sh OUT_DIR                  (OUT_DIR gets gs/ and work/)
# Environment (every input path; user decision 4: no location is built in):
#   OXILEAN_LEAN_LIB    the toolchain's lib/lean           OXILEAN_LEAN_SRC   Lean's source root (src/lean)
#   OXILEAN_LIBRARY     the Init dump of part 1b           OXILEAN_TREES      the G-S trees of part 1h
#   OXILEAN_GUARD       optional command prefix for every pass (e.g. a memory guard and its limit)
#   PRELUDE_READING     optional: operational (default) or literal
set -euo pipefail
[ $# -eq 1 ] || { sed -n '2,8p' "$0" | sed 's/^# \{0,1\}//' >&2; exit 2; }
OUT="$1"
for v in OXILEAN_LEAN_LIB OXILEAN_LEAN_SRC OXILEAN_LIBRARY OXILEAN_TREES; do [ -n "${!v:-}" ] || { sed -n '2,8p' "$0" | sed 's/^# \{0,1\}//' >&2; exit 2; }; done
HERE="$(cd "$(dirname "$0")" && pwd)"
# shellcheck disable=SC2206 # the guard is a command and its arguments
GUARD=(${OXILEAN_GUARD:-})
mkdir -p "$OUT/gs" "$OUT/work"
${GUARD[@]+"${GUARD[@]}"} python3 -I "$HERE/olean_reader.py" --lib-dir "$OXILEAN_LEAN_LIB" --root Init --root Std \
  --out "$OUT/work/olean-consts.tsv" --attr-out "$OUT/work/attr-entries.tsv"
${GUARD[@]+"${GUARD[@]}"} python3 -I "$HERE/olean_reader.py" --lib-dir "$OXILEAN_LEAN_LIB" --root Init --root Std \
  --only-prefix Std --out "$OUT/work/std-consts.tsv"
${GUARD[@]+"${GUARD[@]}"} python3 -I "$HERE/build_gs_lists.py" --library "$OXILEAN_LIBRARY" --trees "$OXILEAN_TREES" \
  --src-lean "$OXILEAN_LEAN_SRC" --lean-lib "$OXILEAN_LEAN_LIB" --std-consts "$OUT/work/std-consts.tsv" \
  --attr-entries "$OUT/work/attr-entries.tsv" --d15 "$HERE/d15_oos.tsv" \
  --out "$OUT/gs" ${PRELUDE_READING:+--prelude-reading "$PRELUDE_READING"}
