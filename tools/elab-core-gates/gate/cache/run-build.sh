#!/bin/bash
# Resumable driver: build the cache from a library dump and run G-1.
# usage: run-build.sh WORKTREE DUMP_DIR WORK_DIR [EXPECTED_VERIFIED [EXPECTED_OVERRIDES]]
#   WORKTREE   the repository worktree whose target/release/examples/library is used
#   DUMP_DIR   the dump (e.g. the corpus's Init library dump directory)
#   WORK_DIR   where cache/ and build.out go (the corpus side's gate/cache-work for the pinned Init cache)
#   EXPECTED_VERIFIED  default 67292 (the Init expectation, gate/expected-replay.json)
#   EXPECTED_OVERRIDES default none: 0 kernel overrides of every kind (wave E1, G11-OVERRIDES; cache
#                      format 6 stores isProp, so no inductive type is an override any more)
# Required environment: OXILEAN_MEMGUARD, the memory-guard wrapper (memguard.sh), called as
# `$OXILEAN_MEMGUARD <limit_mb> <command…>`. Re-running rebuilds from scratch into cache/ (the build
# is deterministic).
set -u
[ $# -ge 3 ] && [ -n "${OXILEAN_MEMGUARD:-}" ] || { sed -n '2,12p' "$0" | sed 's/^# \{0,1\}//' >&2; exit 2; }
WT="$1"
DUMP="${2:?DUMP_DIR}"
W="${3:?WORK_DIR}"
EXPECTED="${4:-67292}"
OVERRIDES="${5:-none}"
: "${OXILEAN_MEMGUARD:?set OXILEAN_MEMGUARD to the memory-guard wrapper (memguard.sh)}"
mkdir -p "$W"
rm -rf "$W/cache.tmp"
"$OXILEAN_MEMGUARD" 8000 /usr/bin/time -l "$WT/target/release/examples/library" build "$DUMP" "$W/cache.tmp" --expected-verified "$EXPECTED" --expected-overrides "$OVERRIDES" --g1 > "$W/build.out" 2>&1
rc=$?
echo "EXIT $rc" >> "$W/build.out"
if [ $rc -eq 0 ]; then rm -rf "$W/cache"; mv "$W/cache.tmp" "$W/cache"; fi
exit $rc
