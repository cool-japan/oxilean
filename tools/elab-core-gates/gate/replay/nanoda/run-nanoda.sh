#!/bin/bash
# Driver: nanoda_bin on each config given (default: all four, in order), one Lean-class process at a
# time via the Lean lock at 8000 MB. Resumable: a config with an existing .done marker is skipped.
# Usage: run-nanoda.sh CONFIG_DIR OUT_DIR [CONFIG...]   (CONFIG_DIR/CONFIG.json is read; CONFIG.out, .err,
#   .done go into OUT_DIR)
# Environment (user decision 4, no location built in): OXILEAN_NANODA (the nanoda_bin of the pinned
#   toolchain), OXILEAN_LEAN_GUARD (the Lean lock, called as `<guard> 8000 cmd…`).
set -u
[ $# -ge 2 ] || { sed -n '2,7p' "$0" | sed 's/^# \{0,1\}//' >&2; exit 2; }
for v in OXILEAN_NANODA OXILEAN_LEAN_GUARD; do [ -n "${!v:-}" ] || { sed -n '2,7p' "$0" | sed 's/^# \{0,1\}//' >&2; exit 2; }; done
C="$1"
D="$2"
shift 2
mkdir -p "$D"
NANODA="$OXILEAN_NANODA"
cfgs=("$@")
[ ${#cfgs[@]} -eq 0 ] && cfgs=(leanexport-default oxilean-kernel oxilean-strip oxilean-kernel-dropped-lp)
for c in "${cfgs[@]}"; do
  [ -f "$D/$c.done" ] && { echo "skip $c (done)"; continue; }
  echo "== $c start $(date '+%F %T')"
  /usr/bin/time -l "$OXILEAN_LEAN_GUARD" 8000 "$NANODA" "$C/$c.json" > "$D/$c.out" 2> "$D/$c.err"
  rc=$?
  echo "exit $rc" >> "$D/$c.err"
  echo "== $c exit $rc end $(date '+%F %T')"
  [ $rc -ne 75 ] && touch "$D/$c.done"
  tail -5 "$D/$c.out"; grep -E "real|maximum resident" "$D/$c.err"; grep -v "^\s*[0-9]* *[a-z ]*$" "$D/$c.err" | tail -8
done
