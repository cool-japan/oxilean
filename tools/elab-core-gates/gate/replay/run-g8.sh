#!/bin/bash
# Driver: G8 re-measurement with the release oxilean-verify CLI, one run per file, logged.
# Resumable: a run with an existing .done marker is skipped.
# Usage: run-g8.sh OUT_DIR        (every other location from the environment; user decision 4)
#   OXILEAN_VERIFY_BIN  the release oxilean-verify binary     OXILEAN_MEMGUARD  the memory guard (`<guard> 8000 cmd…`)
#   OXILEAN_G8_INIT     the Init 4.37 export (library dump)   OXILEAN_G8_SLICE  the Mathlib slice 4.37 export
#   OXILEAN_G8_INIT432  the Init 4.32 export                  OXILEAN_G8_NAT432 the Nat 4.32 export (refused when pinned)
#   OXILEAN_G8_TIME_LIMIT  seconds one run may take (default 3600); a run it ends exits 142 and names where it stood
#   Output: OUT_DIR (NAME.json, .out, .err, .done per run). The JSON holds every verdict by name (--json-full), and the
#   declarations accepted after a kernel limit was reached (accepted_at_limit).
#   Limits: no wall-clock deadline is armed and the fuel budget is 2^62, which no declaration reaches, so no verdict
#   rests on either; the time limit on the process bounds the run. Compare runs by NAME, not by exit status: the
#   verifier exits 0 when a declaration is unsupported.
#   Sharing (wave E1, G11.e): the library dump shares expressions by Expr.equal (--sharing equal); a
#   LeanExport file by Expr.eqv (--sharing eqv, the verifier's default).
set -u
[ $# -eq 1 ] || { sed -n '2,16p' "$0" | sed 's/^# \{0,1\}//' >&2; exit 2; }
for v in OXILEAN_VERIFY_BIN OXILEAN_MEMGUARD OXILEAN_G8_INIT OXILEAN_G8_SLICE OXILEAN_G8_INIT432 OXILEAN_G8_NAT432; do [ -n "${!v:-}" ] || { sed -n '2,16p' "$0" | sed 's/^# \{0,1\}//' >&2; exit 2; }; done
W="$1"
BIN="$OXILEAN_VERIFY_BIN"
LIMIT="${OXILEAN_G8_TIME_LIMIT:-3600}"
mkdir -p "$W"
run() { # name file extra-args...
  local n="$1" f="$2"; shift 2
  [ -f "$W/$n.done" ] && { echo "skip $n"; return; }
  echo "== $n start $(date '+%F %T')"
  /usr/bin/time -l "$OXILEAN_MEMGUARD" 8000 perl -e 'alarm shift; exec @ARGV or die "exec: $!\n"' "$LIMIT" \
    "$BIN" --limits corpus --decl-fuel 2^62 --decl-timeout none --no-color --json "$W/$n.json" --json-full "$@" "$f" \
    > "$W/$n.out" 2> "$W/$n.err"
  local rc=$?; echo "exit $rc" >> "$W/$n.err"
  # 142 = SIGALRM: the run ended at its time limit, at the declaration after the last line printed.
  [ $rc -eq 142 ] && echo "GATE TIME LIMIT of $LIMIT s reached at the declaration after: $(tail -1 "$W/$n.out")" | tee -a "$W/$n.err"
  [ $rc -ne 75 ] && touch "$W/$n.done"
  echo "== $n exit $rc end $(date '+%F %T')"; tail -3 "$W/$n.out"; grep -E "real|maximum resident" "$W/$n.err"
}
run init-4.37-full "$OXILEAN_G8_INIT" --require-pinned-header --sharing equal
run mathlib-slice-4.37 "$OXILEAN_G8_SLICE" --require-pinned-header --sharing eqv
run init-4.32 "$OXILEAN_G8_INIT432" --sharing eqv
run init-4.32-pinned-refused "$OXILEAN_G8_NAT432" --require-pinned-header --sharing eqv
