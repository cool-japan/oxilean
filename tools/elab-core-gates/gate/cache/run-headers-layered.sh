#!/bin/bash
# Resumable driver: the layered loader gate, one header per process.
# usage: run-headers-layered.sh WORKTREE OUT_DIR HEADERS_TSV PROBE_DIR CACHE_DIR [BASE_CACHE_DIR…]
#   WORKTREE        the repository worktree whose target/release/examples/library is used
#   OUT_DIR         where <header>.out and <header>.exit go (a header with an .exit file is skipped)
#   HEADERS_TSV     the header list (tools/lean-library-dump/gates/headers/headers.tsv for the base's
#                   headers, …/headers-std/headers.tsv for the headers of an importer of the library)
#   PROBE_DIR       what `run.sh probe-headers` wrote from real Lean for that list
#   CACHE_DIR       the cache of the library the headers import
#   BASE_CACHE_DIR  the caches below it, lowest first (none for a library without a base)
# Required environment: OXILEAN_MEMGUARD, the memory-guard wrapper (memguard.sh), called as
# `$OXILEAN_MEMGUARD <limit_mb> <command…>`. Every header of the list is one run of
# `library headers … --only NAME`; the dump's own headers (`dump-exported`, `dump-server`) are run
# too when PROBE_DIR/inputs/dump-exported.lean exists. A run the guard refuses or kills (exit 75,
# 137) leaves no .exit file and is run again by the next call. Exit 0 when every header passed.
set -u
[ $# -ge 5 ] && [ -n "${OXILEAN_MEMGUARD:-}" ] || { sed -n '2,15p' "$0" | sed 's/^# \{0,1\}//' >&2; exit 2; }
WT="$1"
OUT="$2"
LIST="$3"
PROBES="$4"
CACHE="$5"
shift 5
BASES=()
for b in "$@"; do BASES+=(--base-cache "$b"); done
mkdir -p "$OUT"
NAMES=$(grep -v '^#' "$LIST" | cut -f1 | grep -v '^$')
[ -f "$PROBES/inputs/dump-exported.lean" ] && NAMES="$NAMES dump-exported dump-server"
bad=0
for name in $NAMES; do
  if [ ! -f "$OUT/$name.exit" ]; then
    "$OXILEAN_MEMGUARD" 8000 "$WT/target/release/examples/library" headers "$CACHE" "$LIST" "$PROBES" \
      --only "$name" ${BASES[@]+"${BASES[@]}"} > "$OUT/$name.out" 2>&1
    rc=$?
    if [ $rc -eq 75 ] || [ $rc -eq 137 ]; then echo "$name: guard exit $rc, run again"; bad=1; continue; fi
    echo "$rc" > "$OUT/$name.exit"
  fi
  rc=$(cat "$OUT/$name.exit")
  echo "$name exit $rc: $(grep -c ' PASS$' "$OUT/$name.out") line(s) PASS"
  [ "$rc" = 0 ] || bad=1
done
exit $bad
