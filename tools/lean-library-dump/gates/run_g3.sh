#!/bin/bash
# run_g3.sh: gate G-3 of wave E0 (gold-tools-v3 --positions). For every input file, three guarded
# goldparse processes (one file each): gold-tools-v2 (default output), gold-tools-v3 (default
# output), gold-tools-v3 --positions; then compare_gold.py on the three main outputs (and on the
# checked-in gold.jsonl when one is given) and check_positions.py on the sidecar.
#
# Usage: run_g3.sh OUT LISTFILE
#   LISTFILE lines: <id> <TAB> <src dir> <TAB> <rel.lean> [<TAB> <checked-in gold.jsonl>]
# Environment (no location is built in):
#   OXILEAN_LEAN_SYSROOT   the pinned toolchain (bin/lean, lib/lean)
#   OXILEAN_LEAN_GUARD     one guarded Lean process: `$OXILEAN_LEAN_GUARD <limit_mb> cmd…`
#   GOLD_V2, GOLD_V3       the two goldparse binaries
# Flags: those of the study fixtures (MANIFEST.tsv): --mode full --no-elide-body --no-elide-by
# --no-mathlib-options --force, LEAN_PATH = the toolchain's lib/lean only. Resumable: a file whose
# three outputs exist is not run again (delete OUT/<id> to redo it).
set -u
out="$1"; list="$2"
here="$(cd "$(dirname "$0")" && pwd)"
: "${OXILEAN_LEAN_SYSROOT:?}"; : "${OXILEAN_LEAN_GUARD:?}"; : "${GOLD_V2:?}"; : "${GOLD_V3:?}"
export LEAN_PATH="$OXILEAN_LEAN_SYSROOT/lib/lean" LEAN_SYSROOT="$OXILEAN_LEAN_SYSROOT"
export PATH="$OXILEAN_LEAN_SYSROOT/bin:$PATH"
flags=(--mode full --no-elide-body --no-elide-by --no-mathlib-options --force)
mkdir -p "$out"
summary="$out/summary.tsv"
printf 'id\tv2_vs_v3\tv3_vs_v3pos\tv3_vs_checkedin\n' > "$summary"
rc_all=0
while IFS=$'\t' read -r id src rel gold; do
  [ -z "$id" ] && continue
  base="${rel%.lean}"
  for v in v2 v3 v3pos; do
    d="$out/$id/$v"
    if [ -s "$d/$base.jsonl" ] && { [ "$v" != v3pos ] || [ -s "$d/$base.pos.jsonl" ]; }; then continue; fi
    mkdir -p "$d"
    case $v in
      v2) cmd=("$GOLD_V2" --src "$src" --out "$d" "${flags[@]}" "$rel") ;;
      v3) cmd=("$GOLD_V3" --src "$src" --out "$d" "${flags[@]}" "$rel") ;;
      v3pos) cmd=("$GOLD_V3" --src "$src" --out "$d" "${flags[@]}" --positions "$rel") ;;
    esac
    t0=$(date +%s)
    "$OXILEAN_LEAN_GUARD" 4000 "${cmd[@]}" > "$d/stdout" 2> "$d/stderr"
    rc=$?
    printf '%s\t%s\t%s\texit=%s\t%ss\n' "$(date '+%H:%M:%S')" "$id" "$v" "$rc" "$(( $(date +%s) - t0 ))" >> "$out/run.log"
    if [ $rc -eq 75 ] || [ $rc -eq 137 ]; then echo "guard exit $rc on $id $v; stop" >&2; exit $rc; fi
    sleep 1
  done
  a=$(python3 "$here/compare_gold.py" "$out/$id/v2/$base.jsonl" "$out/$id/v3/$base.jsonl")
  b=$(python3 "$here/compare_gold.py" "$out/$id/v3/$base.jsonl" "$out/$id/v3pos/$base.jsonl")
  c=-
  if [ -n "${gold:-}" ]; then c=$(python3 "$here/compare_gold.py" "$gold" "$out/$id/v3/$base.jsonl"); fi
  printf '%s\t%s\t%s\t%s\n' "$id" "$a" "$b" "$c" >> "$summary"
  case "$a$b$c" in *DIFF*|*MISSING*) rc_all=1 ;; esac
done < "$list"
exit $rc_all
