#!/bin/bash
# GK-B10: after SIGTERM and after SIGHUP the terminal must be restored: tmux reports
# `0 1 0` for alternate screen, cursor shown and mouse capture, and `stty -a` shows icanon and
# echo.
# Usage: scripts/signal_check.sh [path/to/oxilean-tui]
set -u
here="$(cd "$(dirname "$0")" && pwd)"
bin="${1:-$here/../../../target/debug/oxilean-tui}"
fixture="$here/../../oxilean-elab/tests/fixtures/steps/s10_fail_mid.lean"
fail=0
for sig in TERM HUP; do
  s="tuifix-sig-$$-$sig"
  out="$(mktemp "${TMPDIR:-/tmp}/tuifix-stty.XXXXXX")"
  tmux new-session -d -s "$s" -x 140 -y 45 bash --norc
  sleep 0.5
  tmux send-keys -t "$s" "\"$bin\" \"$fixture\" --line 7 --col 5" Enter
  sleep 2
  pid="$(pgrep -n -f "oxilean-tui $fixture")"
  before="$(tmux display -p -t "$s" '#{alternate_on} #{cursor_flag} #{mouse_any_flag}')"
  kill "-$sig" "$pid"
  sleep 1
  flags="$(tmux display -p -t "$s" '#{alternate_on} #{cursor_flag} #{mouse_any_flag}')"
  tmux send-keys -t "$s" "stty -a > \"$out\"" Enter
  sleep 1
  icanon="$(grep -o -w -e '-icanon' -e 'icanon' "$out" | head -1)"
  echo_="$(grep -o -w -e '-echo' -e 'echo' "$out" | head -1)"
  if [ "$flags" = "0 1 0" ] && [ "$icanon" = "icanon" ] && [ "$echo_" = "echo" ]; then
    echo "SIG$sig: ok (before: '$before', after: '$flags', $icanon, $echo_)"
  else
    echo "SIG$sig: FAIL (before: '$before', after: '$flags', stty: $icanon $echo_)"
    fail=1
  fi
  tmux kill-session -t "$s" 2>/dev/null
  rm -f "$out"
done
exit $fail
