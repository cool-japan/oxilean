#!/bin/bash
# run_file.sh: `librarydump file` over a set of .lean files, one guarded process per file, serial
# (wave E0 parts 1f and 1i; gatekeeper GK-10). Resumable: a file whose commands.jsonl exists is
# skipped.
# Usage: run_file.sh --async true|false OUT FILE.lean...
#   --async false  the infoview oracle's mode (steps.jsonl, gate G-Y); the macro calls are recorded
#   --async true   the mode of `lean -o` and of the toolchain's .olean files (gate G-S)
#   A resumed OUT must have been started with the same mode (OUT/mode.txt).
# Environment: OXILEAN_LEAN_SYSROOT (toolchain; LEAN_PATH is its lib/lean only), OXILEAN_LEAN_GUARD
#   (`$OXILEAN_LEAN_GUARD <limit_mb> cmd…`), LIBRARYDUMP (the built librarydump binary),
#   OXILEAN_FILE_LIMIT_MB (default 4000), OXILEAN_FILE_EXTRA (more arguments for every file, e.g.
#   `--macro-calls false` for the transparency check of the macro-call recorder).
# Log: OUT/run.log (stem, exit, wall s, peak RSS bytes); the timings of each run are in
#   OUT/<stem>.stdout and OUT/<stem>.time, not in the recorded files.
set -u
usage() { sed -n '2,15p' "$0" | sed 's/^# \{0,1\}//' >&2; exit 2; }
[ "${1:-}" = "--async" ] || usage
mode="${2:-}"
case "$mode" in true|false) ;; *) usage ;; esac
shift 2
[ $# -ge 1 ] || usage
out="$1"; shift
: "${OXILEAN_LEAN_SYSROOT:?}"; : "${OXILEAN_LEAN_GUARD:?}"; : "${LIBRARYDUMP:?}"
limit="${OXILEAN_FILE_LIMIT_MB:-4000}"
# shellcheck disable=SC2206 # extra arguments are words by design
extra=(${OXILEAN_FILE_EXTRA:-})
export LEAN_PATH="$OXILEAN_LEAN_SYSROOT/lib/lean" LEAN_SYSROOT="$OXILEAN_LEAN_SYSROOT"
mkdir -p "$out"
if [ -e "$out/mode.txt" ]; then
  if [ "$(cat "$out/mode.txt")" != "async=$mode ${OXILEAN_FILE_EXTRA:-}" ]; then
    echo "run_file.sh: $out was started as '$(cat "$out/mode.txt")'; refusing" >&2
    exit 2
  fi
else
  printf '%s' "async=$mode ${OXILEAN_FILE_EXTRA:-}" > "$out/mode.txt"
fi
log="$out/run.log"
[ -s "$log" ] || printf 'stem\texit\tseconds\tpeak_rss\n' > "$log"
for f in "$@"; do
  stem=$(basename "$f" .lean)
  [ -s "$out/$stem.commands.jsonl" ] && continue
  t0=$(date +%s)
  "$OXILEAN_LEAN_GUARD" "$limit" /usr/bin/time -l -o "$out/$stem.time" "$LIBRARYDUMP" file --src "$f" --out "$out" \
    --async "$mode" ${extra[@]+"${extra[@]}"} > "$out/$stem.stdout" 2> "$out/$stem.stderr"
  rc=$?
  rss=$(awk '/maximum resident set size/ {print $1}' "$out/$stem.time" 2>/dev/null)
  printf '%s\t%s\t%s\t%s\n' "$stem" "$rc" "$(( $(date +%s) - t0 ))" "${rss:-?}" >> "$log"
  if [ $rc -eq 75 ] || [ $rc -eq 137 ]; then echo "guard exit $rc on $stem; rerun to resume" >&2; exit $rc; fi
done
