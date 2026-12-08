#!/bin/bash
# GK-B11: without a terminal on stdin or stdout the TUI must refuse to start within one second,
# with a message on stderr and a non-zero exit code.
# Usage: scripts/notty_check.sh [path/to/oxilean-tui]
set -u
here="$(cd "$(dirname "$0")" && pwd)"
bin="${1:-$here/../../../target/debug/oxilean-tui}"
fixture="$here/../../oxilean-elab/tests/fixtures/steps/s10_fail_mid.lean"
tmp="$(mktemp -d "${TMPDIR:-/tmp}/tuifix-notty.XXXXXX")"
fail=0
check() {
  local what="$1" rc="$2" secs="$3" err="$4"
  if [ "$rc" != "0" ] && [ "$secs" -le 1 ] && [ -s "$err" ]; then
    echo "$what: ok (exit $rc in ${secs}s: $(head -1 "$err"))"
  else
    echo "$what: FAIL (exit $rc, ${secs}s, stderr: $(head -1 "$err"))"
    fail=1
  fi
}
start=$SECONDS
perl -e 'alarm 5; exec @ARGV' "$bin" "$fixture" < /dev/null > "$tmp/out1" 2> "$tmp/err1"
check "stdin from /dev/null" "$?" "$((SECONDS - start))" "$tmp/err1"
# Stdout to a file with stdin on a terminal: run under a pseudo-terminal (`script`), so only
# stdout is not a terminal and the message must name standard output.
start=$SECONDS
inner="perl -e 'alarm 5; exec @ARGV' '$bin' '$fixture' > '$tmp/out2' 2> '$tmp/err2'; echo \$? > '$tmp/rc2'"
if script --version > /dev/null 2>&1; then
  # util-linux script
  script -qec "$inner" /dev/null < /dev/null > /dev/null 2>&1
else
  # BSD / macOS script
  script -q /dev/null sh -c "$inner" < /dev/null > /dev/null 2>&1
fi
rc2="$(cat "$tmp/rc2" 2> /dev/null || echo missing)"
check "stdout to a file (stdin a pty)" "$rc2" "$((SECONDS - start))" "$tmp/err2"
if ! grep -q "standard output is not a terminal" "$tmp/err2" 2> /dev/null; then
  echo "stdout to a file (stdin a pty): FAIL (stderr does not name standard output: $(head -1 "$tmp/err2" 2> /dev/null))"
  fail=1
fi
if [ -s "$tmp/out2" ]; then echo "stdout to a file: FAIL (screen sequences were written)"; fail=1; fi
rm -rf "$tmp"
exit $fail
