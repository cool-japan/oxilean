#!/bin/bash
# run_trees.sh: real Lean's syntax trees with positions for a list of source files (wave E0 part
# 1h: every source file of Init and Std; part 1i: a sample of Lean's tests). One guarded goldparse
# process per file, serial, resumable (a file whose two compressed outputs exist is skipped), one
# log line per file. Run it in the foreground of a background job (no nohup, no &).
#
# Usage: run_trees.sh SRCROOT OUT LISTFILE
#   LISTFILE: one path per line, relative to SRCROOT (e.g. Init/Data/List/Basic.lean); the main
#   module name is derived from the path (Init/Data/List/Basic.lean -> Init.Data.List.Basic).
# Output: OUT/<rel without .lean>.jsonl.gz and .pos.jsonl.gz (gzip -9, RFC 1952) = goldparse's
#   main output and positions sidecar (gold-tools-v3 _FORMAT and _POSITIONS); OUT/_tokensets etc.
#   (goldparse's shared sets); OUT/options.txt (the -D options of the run; a resumed run refuses
#   other options); OUT/run.log: date, rel, exit, wall seconds, peak RSS bytes, bytes of the two
#   outputs before compression, bytes after, elab_error_commands (commands with an elaboration
#   error, goldparse's `stats.elab_error_commands`), elab_errors (error messages of all commands),
#   header_errors; OUT/failed/<rel>.stderr for failures.
# Flags: --mode full --no-elide-body --no-elide-by --no-mathlib-options --positions (complete trees,
#   every command elaborated so that the file's own notations are parsed as Lean parses them).
# Environment (no location is built in):
#   OXILEAN_LEAN_SYSROOT   the pinned toolchain; LEAN_PATH is its lib/lean only
#   OXILEAN_LEAN_GUARD     `$OXILEAN_LEAN_GUARD <limit_mb> cmd…` runs one guarded Lean process
#   GOLDPARSE              the gold-tools-v3 goldparse binary
#   OXILEAN_TREES_LIMIT_MB memory limit per process (default 4000)
#   OXILEAN_TREES_GAP_S    pause between files, so that other Lean jobs get the lock (default 2)
#   OXILEAN_TREES_OPTIONS  `-D name=value …` passed to goldparse before the header is processed: the
#                          options of Lean's own build of Init and Std, printed by
#                          `gates/lean_build_options.py --lean-src <Lean repository> --format d-args`
#                          (gatekeeper GK-22; empty: no options). goldparse itself keeps
#                          `Elab.async false` (it reads each command's messages after the command).
# Exit: 0 all done (failures are logged, not fatal); 75/137 from the guard stop the run (rerun it).
set -u
src="$1"; out="$2"; list="$3"
: "${OXILEAN_LEAN_SYSROOT:?}"; : "${OXILEAN_LEAN_GUARD:?}"; : "${GOLDPARSE:?}"
limit="${OXILEAN_TREES_LIMIT_MB:-4000}"; gap="${OXILEAN_TREES_GAP_S:-2}"
opts="${OXILEAN_TREES_OPTIONS:-}"
# shellcheck disable=SC2206 # the options are words by design
opt_args=($opts)
export LEAN_PATH="$OXILEAN_LEAN_SYSROOT/lib/lean" LEAN_SYSROOT="$OXILEAN_LEAN_SYSROOT"
export PATH="$OXILEAN_LEAN_SYSROOT/bin:$PATH"
work="$out/_work"; mkdir -p "$work" "$out/failed"
log="$out/run.log"
if [ -e "$out/options.txt" ]; then
  if [ "$(cat "$out/options.txt")" != "$opts" ]; then
    echo "run_trees.sh: $out was started with other options ($(cat "$out/options.txt")); refusing" >&2
    exit 2
  fi
else
  printf '%s' "$opts" > "$out/options.txt"
fi
[ -s "$log" ] || printf 'date\trel\texit\tseconds\tpeak_rss\tbytes\tgz_bytes\telab_error_commands\telab_errors\theader_errors\n' > "$log"
# errors <main output>: the three error columns, from the header's stats and every command record
errors() {
  python3 -I -c '
import json, sys
cmds = errs = hdr = 0
with open(sys.argv[1], encoding="utf-8") as fh:
    for k, line in enumerate(fh):
        r = json.loads(line)
        if k == 0:
            cmds = r["stats"]["elab_error_commands"]
            hdr = len(r.get("header_errors", []))
        else:
            errs += sum(1 for e in r.get("errors", []) if e.get("severity") == "error")
print(f"{cmds}\t{errs}\t{hdr}")' "$1"
}
while IFS= read -r rel; do
  [ -z "$rel" ] && continue
  base="${rel%.lean}"
  if [ -s "$out/$base.jsonl.gz" ] && [ -s "$out/$base.pos.jsonl.gz" ]; then continue; fi
  tf="$work/time.txt"; rm -f "$tf" "$work/$base.jsonl" "$work/$base.pos.jsonl"
  t0=$(date +%s)
  "$OXILEAN_LEAN_GUARD" "$limit" /usr/bin/time -l -o "$tf" "$GOLDPARSE" --src "$src" --out "$work" \
    --mode full --no-elide-body --no-elide-by --no-mathlib-options --force --positions \
    ${opt_args[@]+"${opt_args[@]}"} "$rel" \
    > "$work/stdout" 2> "$work/stderr"
  rc=$?
  secs=$(( $(date +%s) - t0 ))
  rss=$(awk '/maximum resident set size/ {print $1}' "$tf" 2>/dev/null)
  if [ $rc -eq 75 ] || [ $rc -eq 137 ]; then
    printf '%s\t%s\t%s\t%s\t%s\t-\t-\t-\t-\t-\n' "$(date '+%Y-%m-%dT%H:%M:%S')" "$rel" "$rc" "$secs" "${rss:-?}" >> "$log"
    mkdir -p "$(dirname "$out/failed/$base")"; cp "$work/stderr" "$out/failed/$base.stderr"
    echo "guard exit $rc on $rel; stopping (rerun to resume)" >&2
    exit $rc
  fi
  if [ $rc -ne 0 ] || ! grep -q "^DONE" "$work/stdout" || [ ! -s "$work/$base.jsonl" ] || [ ! -s "$work/$base.pos.jsonl" ]; then
    mkdir -p "$(dirname "$out/failed/$base")"
    cat "$work/stdout" "$work/stderr" > "$out/failed/$base.stderr"
    printf '%s\t%s\t%s\t%s\t%s\t-\t-\t-\t-\t-\n' "$(date '+%Y-%m-%dT%H:%M:%S')" "$rel" "${rc}" "$secs" "${rss:-?}" >> "$log"
  else
    raw=$(( $(wc -c < "$work/$base.jsonl") + $(wc -c < "$work/$base.pos.jsonl") ))
    ecols=$(errors "$work/$base.jsonl")
    mkdir -p "$(dirname "$out/$base")"
    gzip -9 -n -c "$work/$base.jsonl" > "$out/$base.jsonl.gz.tmp" && mv "$out/$base.jsonl.gz.tmp" "$out/$base.jsonl.gz"
    gzip -9 -n -c "$work/$base.pos.jsonl" > "$out/$base.pos.jsonl.gz.tmp" && mv "$out/$base.pos.jsonl.gz.tmp" "$out/$base.pos.jsonl.gz"
    gz=$(( $(wc -c < "$out/$base.jsonl.gz") + $(wc -c < "$out/$base.pos.jsonl.gz") ))
    rm -f "$work/$base.jsonl" "$work/$base.pos.jsonl" "$out/failed/$base.stderr"
    printf '%s\t%s\t0\t%s\t%s\t%s\t%s\t%s\n' "$(date '+%Y-%m-%dT%H:%M:%S')" "$rel" "$secs" "${rss:-?}" "$raw" "$gz" "$ecols" >> "$log"
  fi
  # the shared token/kind sets live in OUT, not in the staging directory
  for d in _tokensets _kindsets _allkindsets; do
    if [ -d "$work/$d" ]; then mkdir -p "$out/$d"; cp -n "$work/$d"/*.txt "$out/$d/" 2>/dev/null; fi
  done
  sleep "$gap"
done < "$list"
exit 0
