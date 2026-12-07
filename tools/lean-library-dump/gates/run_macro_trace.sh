#!/bin/bash
# run_macro_trace.sh: the second route of the macro census (gatekeeper GK-7; the verifier's r11).
# Runs plain `lean` on each yardstick file with `trace.Elab.step` on (raw syntax, depth 2) and
# `Elab.async false` (the census's mode), messages as JSON, one guarded process per file, serial;
# and once `lean --run trace/MacroKinds.lean` (the macro kinds of `import Init`, builtins included).
# Resumable: a file whose OUT/<stem>.trace.jsonl exists is skipped.
# Usage: run_macro_trace.sh OUT FILE.lean...
# Environment: OXILEAN_LEAN_SYSROOT (toolchain; LEAN_PATH is its lib/lean only), OXILEAN_LEAN_GUARD
#   (`$OXILEAN_LEAN_GUARD <limit_mb> cmd…`), OXILEAN_FILE_LIMIT_MB (default 4000).
# Output: OUT/<stem>.trace.jsonl (`lean --json`), OUT/macro-kinds.txt, OUT/run.log.
set -u
[ $# -ge 2 ] || { sed -n '2,11p' "$0" | sed 's/^# \{0,1\}//' >&2; exit 2; }
out="$1"; shift
: "${OXILEAN_LEAN_SYSROOT:?}"; : "${OXILEAN_LEAN_GUARD:?}"
here="$(cd "$(dirname "$0")" && pwd)"
limit="${OXILEAN_FILE_LIMIT_MB:-4000}"
export LEAN_PATH="$OXILEAN_LEAN_SYSROOT/lib/lean" LEAN_SYSROOT="$OXILEAN_LEAN_SYSROOT"
export PATH="$OXILEAN_LEAN_SYSROOT/bin:$PATH"
mkdir -p "$out"
log="$out/run.log"
[ -s "$log" ] || printf 'stem\texit\tseconds\n' > "$log"
if [ ! -s "$out/macro-kinds.txt" ]; then
  "$OXILEAN_LEAN_GUARD" "$limit" lean --run "$here/trace/MacroKinds.lean" "$out/macro-kinds.txt.tmp" > "$out/macro-kinds.out" 2>&1
  rc=$?
  [ $rc -eq 0 ] || { echo "MacroKinds exit $rc" >&2; exit $rc; }
  mv "$out/macro-kinds.txt.tmp" "$out/macro-kinds.txt"
fi
for f in "$@"; do
  stem=$(basename "$f" .lean)
  [ -s "$out/$stem.trace.jsonl" ] && continue
  t0=$(date +%s)
  # lean exits 1 when the file has errors (intended in some fixtures): the trace is still complete
  "$OXILEAN_LEAN_GUARD" "$limit" lean --json -D Elab.async=false -D trace.Elab.step=true -D pp.raw=true \
    -D pp.raw.maxDepth=2 "$f" > "$out/$stem.trace.jsonl.tmp" 2> "$out/$stem.stderr"
  rc=$?
  printf '%s\t%s\t%s\n' "$stem" "$rc" "$(( $(date +%s) - t0 ))" >> "$log"
  if [ $rc -eq 75 ] || [ $rc -eq 137 ]; then echo "guard exit $rc on $stem; rerun to resume" >&2; exit $rc; fi
  mv "$out/$stem.trace.jsonl.tmp" "$out/$stem.trace.jsonl"
done
