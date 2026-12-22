#!/bin/bash
# Driver: the plan 5.3 replay gate command, logged. Rerunnable (overwrites its log).
# usage: run-gate.sh LOG_DIR [test-filter]   (default: all ignored tests of replay_gate)
# Environment (user decision 4, no location built in): OXILEAN_WORKTREE (the repository worktree),
#   OXILEAN_LIBRARY_EXPORT (the Init export), OXILEAN_LIBRARY_EXPECTED (expected-replay.json),
#   OXILEAN_MEMGUARD and OXILEAN_CARGOLOCK (the guard `<guard> 8000 cmd…` and the cargo lock wrapper).
#   The log goes into LOG_DIR (gate-run[-FILTER].log), the verdicts by name into LOG_DIR/replay-events.tsv.
#   The gate arms no wall-clock deadline and a fuel budget no declaration reaches (2^62); OXILEAN_GATE_TIME_LIMIT
#   (seconds, default 3600) bounds the process, which then names the declaration it stood at and exits.
set -u
[ $# -ge 1 ] && [ $# -le 2 ] || { sed -n '2,9p' "$0" | sed 's/^# \{0,1\}//' >&2; exit 2; }
for v in OXILEAN_WORKTREE OXILEAN_LIBRARY_EXPORT OXILEAN_LIBRARY_EXPECTED OXILEAN_MEMGUARD OXILEAN_CARGOLOCK; do [ -n "${!v:-}" ] || { sed -n '2,9p' "$0" | sed 's/^# \{0,1\}//' >&2; exit 2; }; done
mkdir -p "$1" || exit 2
OUT="$(cd "$1" && pwd)"
FILTER=${2:-}
LOG=$OUT/gate-run${FILTER:+-$FILTER}.log
cd "$OXILEAN_WORKTREE" || exit 2
export CARGO_BUILD_JOBS=3 OXILEAN_LIBRARY_EXPORT OXILEAN_LIBRARY_EXPECTED
export OXILEAN_GATE_TIME_LIMIT="${OXILEAN_GATE_TIME_LIMIT:-3600}" OXILEAN_REPLAY_EVENTS_OUT="$OUT/replay-events.tsv"
{
  echo "start $(date '+%F %T')"
  /usr/bin/time -l "$OXILEAN_MEMGUARD" 8000 "$OXILEAN_CARGOLOCK" \
    cargo test --release -p oxilean-verify --test replay_gate -- --ignored --nocapture --test-threads=1 $FILTER
  echo "exit $? end $(date '+%F %T')"
} > "$LOG" 2>&1
tail -60 "$LOG"
