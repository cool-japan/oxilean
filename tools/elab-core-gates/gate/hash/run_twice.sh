#!/bin/bash
# G-2: two hash-vectors runs (wave E0). Usage: run_twice.sh LIBRARYDUMP_BIN INPUT_DIR OUT_DIR
#   INPUT_DIR holds texts.jsonl and name-arrays.jsonl (the corpus side's gate/hash); OUT_DIR gets
#   vectors.run{1,2}.tsv, time.*, stdout.*, stderr.*.
# Environment (user decision 4, no location built in): OXILEAN_LEAN_SYSROOT (the pinned toolchain),
#   OXILEAN_LEAN_GUARD (the Lean lock/guard, called as `<guard> 4000 cmd…`).
set -u
[ $# -eq 3 ] || { sed -n '2,6p' "$0" | sed 's/^# \{0,1\}//' >&2; exit 2; }
for v in OXILEAN_LEAN_SYSROOT OXILEAN_LEAN_GUARD; do [ -n "${!v:-}" ] || { sed -n '2,6p' "$0" | sed 's/^# \{0,1\}//' >&2; exit 2; }; done
I="$2"
H="$3"
mkdir -p "$H"
SR="$OXILEAN_LEAN_SYSROOT"
export LEAN_SYSROOT="$SR" LEAN_PATH="$SR/lib/lean"
for r in 1 2; do
  "$OXILEAN_LEAN_GUARD" 4000 /usr/bin/time -l -o "$H/time.$r" "$1" hash-vectors \
    --out "$H/vectors.run$r.tsv" --texts "$I/texts.jsonl" --name-arrays "$I/name-arrays.jsonl" \
    > "$H/stdout.$r" 2> "$H/stderr.$r"
  echo "run $r exit=$?"
  grep -E 'real|maximum resident' "$H/time.$r"
  cat "$H/stdout.$r"
  head -c 400 "$H/stderr.$r"
  sleep 2
done
