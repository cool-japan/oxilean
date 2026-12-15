#!/bin/bash
# Resumable driver: build the cache of a library over a base (Std over Init) and run the layered G-1.
# usage: run-build-layered.sh WORKTREE DUMP_DIR WORK_DIR EXPECTED_VERIFIED BASE_DUMP_DIR BASE_CACHE_DIR [EXPECTED_OVERRIDES]
#   WORKTREE           the repository worktree whose target/release/examples/library is used
#   DUMP_DIR           the layered dump (its bases.tsv pins the base dump)
#   WORK_DIR           where cache/ and build.out go: a NEW directory beside the base's, never the base's own
#   EXPECTED_VERIFIED  the events of the library's own export that must verify (Std 4.37: 51084)
#   BASE_DUMP_DIR      the base's dump (opened under the pins of DUMP_DIR/bases.tsv)
#   BASE_CACHE_DIR     the base's cache, built from that dump (its pin goes into the new index)
#   EXPECTED_OVERRIDES default none: 0 kernel overrides of every kind
# Required environment: OXILEAN_MEMGUARD, the memory-guard wrapper (memguard.sh), called as
# `$OXILEAN_MEMGUARD <limit_mb> <command…>`. The base's export is replayed before the library's, in
# one environment; the build refuses to write unless every event of both verifies. Re-running
# rebuilds from scratch into cache/ (the build is deterministic); the base's cache is only read.
set -u
[ $# -ge 6 ] && [ -n "${OXILEAN_MEMGUARD:-}" ] || { sed -n '2,14p' "$0" | sed 's/^# \{0,1\}//' >&2; exit 2; }
WT="$1"
DUMP="$2"
W="$3"
EXPECTED="$4"
BASE_DUMP="$5"
BASE_CACHE="$6"
OVERRIDES="${7:-none}"
mkdir -p "$W"
rm -rf "$W/cache.tmp"
"$OXILEAN_MEMGUARD" 8000 /usr/bin/time -l "$WT/target/release/examples/library" build "$DUMP" "$W/cache.tmp" \
  --base "$BASE_DUMP" --base-cache "$BASE_CACHE" \
  --expected-verified "$EXPECTED" --expected-overrides "$OVERRIDES" --g1 > "$W/build.out" 2>&1
rc=$?
echo "EXIT $rc" >> "$W/build.out"
if [ $rc -eq 0 ]; then rm -rf "$W/cache"; mv "$W/cache.tmp" "$W/cache"; fi
exit $rc
