#!/bin/bash
# run_h1.sh: the H1 cost sample (wave E0 part 1i). For every listed test file: a fresh directory
# OUT/<stem>/ with a copy of the file, then `librarydump file` and `goldparse --positions`, each one
# guarded process, serial, with a wall-clock cap. Resumable (a file whose summary line exists in
# OUT/runs.tsv is skipped).
# Usage: run_h1.sh SRCDIR OUT LISTFILE      (LISTFILE: file names relative to SRCDIR)
# Environment: OXILEAN_LEAN_SYSROOT, OXILEAN_LEAN_GUARD, LIBRARYDUMP, GOLDPARSE;
#   OXILEAN_H1_LIMIT_MB (default 4000), OXILEAN_H1_CAP_S (wall-clock cap per run, default 900),
#   OXILEAN_H1_ASYNC (the `librarydump file --async` mode, default false: the infoview oracle's mode,
#   the mode of the recorded sample; gatekeeper GK-10).
# OUT/runs.tsv: stem, tool, exit, wall seconds, peak RSS bytes, output bytes.
set -u
src="$1"; out="$2"; list="$3"
: "${OXILEAN_LEAN_SYSROOT:?}"; : "${OXILEAN_LEAN_GUARD:?}"; : "${LIBRARYDUMP:?}"; : "${GOLDPARSE:?}"
limit="${OXILEAN_H1_LIMIT_MB:-4000}"; cap="${OXILEAN_H1_CAP_S:-900}"; async="${OXILEAN_H1_ASYNC:-false}"
export LEAN_PATH="$OXILEAN_LEAN_SYSROOT/lib/lean" LEAN_SYSROOT="$OXILEAN_LEAN_SYSROOT"
export PATH="$OXILEAN_LEAN_SYSROOT/bin:$PATH"
mkdir -p "$out"
runs="$out/runs.tsv"
[ -s "$runs" ] || printf 'stem\ttool\texit\tseconds\tpeak_rss\toutput_bytes\n' > "$runs"
while IFS= read -r f; do
  [ -z "$f" ] && continue
  stem="${f%.lean}"
  grep -q "^$stem	goldparse	" "$runs" && continue
  d="$out/$stem"; rm -rf "$d"; mkdir -p "$d/src" "$d/file" "$d/trees"
  cp "$src/$f" "$d/src/$f"
  t0=$(date +%s)
  "$OXILEAN_LEAN_GUARD" "$limit" /usr/bin/time -l -o "$d/file.time" timeout "$cap" \
    "$LIBRARYDUMP" file --src "$d/src/$f" --out "$d/file" --async "$async" > "$d/file.stdout" 2> "$d/file.stderr"
  rc=$?
  rss=$(awk '/maximum resident set size/ {print $1}' "$d/file.time" 2>/dev/null)
  bytes=$(cat "$d/file"/* 2>/dev/null | wc -c | tr -d ' ')
  printf '%s\tfile\t%s\t%s\t%s\t%s\n' "$stem" "$rc" "$(( $(date +%s) - t0 ))" "${rss:-?}" "$bytes" >> "$runs"
  if [ $rc -eq 75 ] || [ $rc -eq 137 ]; then echo "guard exit $rc on $stem (file)" >&2; fi
  sleep 1
  t0=$(date +%s)
  "$OXILEAN_LEAN_GUARD" "$limit" /usr/bin/time -l -o "$d/goldparse.time" timeout "$cap" \
    "$GOLDPARSE" --src "$d/src" --out "$d/trees" --mode full --no-elide-body --no-elide-by \
    --no-mathlib-options --force --positions "$f" > "$d/goldparse.stdout" 2> "$d/goldparse.stderr"
  rc=$?
  rss=$(awk '/maximum resident set size/ {print $1}' "$d/goldparse.time" 2>/dev/null)
  bytes=$(cat "$d/trees/$stem.jsonl" "$d/trees/$stem.pos.jsonl" 2>/dev/null | wc -c | tr -d ' ')
  printf '%s\tgoldparse\t%s\t%s\t%s\t%s\n' "$stem" "$rc" "$(( $(date +%s) - t0 ))" "${rss:-?}" "$bytes" >> "$runs"
  if [ $rc -eq 75 ] || [ $rc -eq 137 ]; then echo "guard exit $rc on $stem (goldparse)" >&2; fi
  sleep 1
done < "$list"
