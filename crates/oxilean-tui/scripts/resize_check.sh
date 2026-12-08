#!/bin/bash
# GK-B09: shrink the terminal several times within one second in each of the five modes; the
# TUI must keep running, and `q` must then end it with exit code 0.
# Usage: scripts/resize_check.sh [path/to/oxilean-tui]   (run from the crate directory or anywhere)
set -u
here="$(cd "$(dirname "$0")" && pwd)"
bin="${1:-$here/../../../target/debug/oxilean-tui}"
fixture="$here/../../oxilean-elab/tests/fixtures/steps/s10_fail_mid.lean"
fail=0
for mode in 1 2 3 4 5; do
  s="tuifix-resize-$$-$mode"
  rc_file="$(mktemp "${TMPDIR:-/tmp}/tuifix-rc.XXXXXX")"
  tmux new-session -d -s "$s" -x 140 -y 45 "bash -c '\"$bin\" \"$fixture\" --line 7 --col 5; echo \$? > \"$rc_file\"; sleep 30'"
  sleep 1.5
  tmux send-keys -t "$s" "$mode"
  sleep 0.5
  # Two shrinks back to back, a short pause (the frame is drawn while the terminal is smaller
  # than the size of the first queued event), two more, a pause, and back to the start size:
  # the sequence 140x45 139x44 138x43 20x5 1x1 140x45 within about one second.
  # Before it, twenty one-cell shrinks 10 ms apart: each gives the loop a chance to draw a
  # frame that is already smaller than the event it handles.
  for i in $(seq 1 20); do
    tmux resize-window -t "$s" -x $((140 - i)) -y $((45 - i))
    sleep 0.01
  done
  tmux resize-window -t "$s" -x 140 -y 45
  sleep 0.3
  for size in "139 44" "138 43" pause "20 5" "1 1" pause "140 45"; do
    if [ "$size" = pause ]; then sleep 0.4; continue; fi
    set -- $size
    tmux resize-window -t "$s" -x "$1" -y "$2"
  done
  sleep 1
  alive="$(tmux list-panes -t "$s" -F '#{pane_current_command}' 2>/dev/null)"
  tmux send-keys -t "$s" q
  sleep 1
  rc="$(cat "$rc_file")"
  if [ "$rc" != "0" ]; then
    echo "mode $mode: FAIL (exit code '$rc', pane command before q: $alive)"
    fail=1
  else
    echo "mode $mode: ok (survived the resizes, q exited 0)"
  fi
  tmux kill-session -t "$s" 2>/dev/null
  rm -f "$rc_file"
done
exit $fail
