#!/bin/bash
# regen.sh: rerun the infoview oracle recorder (Recorder.lean) on the step fixtures, one Lean
# process per file, and store `<name>.steps.jsonl` (tactic steps) and `<name>.terms.jsonl` (binders,
# scopes and references) next to each `<name>.lean`.
#
# Usage:
#   regen.sh [--check] [--missing] [--dir DIR] [NAME.lean ...]
#
#   --check     do not touch the stored records: regenerate into a temporary directory and compare
#               both files byte for byte; exit 1 when a record differs or is missing
#   --missing   only record fixtures that lack `.steps.jsonl` or `.terms.jsonl` (resume after an
#               interruption)
#   --dir DIR   the fixture directory (default: crates/oxilean-elab/tests/fixtures/steps of this
#               repository, found relative to this script)
#   NAME.lean   only these fixtures of DIR (default: every `*.lean` in DIR)
#
# Environment:
#   OXILEAN_LEAN_BIN   required: a real `lean` of the pinned version (v4.37.0-rc1), or a wrapper that
#                      runs one under a memory guard. It is called as `$OXILEAN_LEAN_BIN --print-prefix`
#                      once, then `LEAN_SYSROOT=<prefix> $OXILEAN_LEAN_BIN --run Recorder.lean FILE TERMS`
#                      once per fixture. There is no default: without the variable the script refuses.
#
# Exit codes: 0 done; 1 `--check` found a difference; 2 usage or environment; 3 the recorder found a
# violated invariant (its stderr names it) or failed; 75 / 137 passed through from a memory guard
# (no room to start / killed), after which the remaining fixtures are not run.
set -u

here="$(cd "$(dirname "$0")" && pwd)"
recorder="$here/Recorder.lean"
dir="$here/../../crates/oxilean-elab/tests/fixtures/steps"
check=0
missing=0
names=()

while [ "$#" -gt 0 ]; do
  case "$1" in
    --check) check=1 ;;
    --missing) missing=1 ;;
    --dir)
      [ "$#" -ge 2 ] || { echo "regen.sh: --dir needs a directory" >&2; exit 2; }
      dir="$2"; shift ;;
    -h|--help) sed -n '2,28p' "$0"; exit 0 ;;
    -*) echo "regen.sh: unknown option $1" >&2; exit 2 ;;
    *) names+=("$1") ;;
  esac
  shift
done

if [ -z "${OXILEAN_LEAN_BIN:-}" ]; then
  echo "regen.sh: OXILEAN_LEAN_BIN is not set; it must name the pinned Lean (or a guarded wrapper). Refusing." >&2
  exit 2
fi
[ -d "$dir" ] || { echo "regen.sh: no fixture directory $dir" >&2; exit 2; }
dir="$(cd "$dir" && pwd)"

if [ "${#names[@]}" -eq 0 ]; then
  for f in "$dir"/*.lean; do
    [ -e "$f" ] && names+=("$(basename "$f")")
  done
fi
[ "${#names[@]}" -gt 0 ] || { echo "regen.sh: no .lean fixtures in $dir" >&2; exit 2; }

prefix="$("$OXILEAN_LEAN_BIN" --print-prefix)"
rc=$?
if [ "$rc" -ne 0 ] || [ -z "$prefix" ]; then
  echo "regen.sh: '$OXILEAN_LEAN_BIN --print-prefix' failed (exit $rc)" >&2
  [ "$rc" -eq 75 ] || [ "$rc" -eq 137 ] && exit "$rc"
  exit 2
fi
prefix="$(printf '%s' "$prefix" | tr -d '\r\n')"

work="$(mktemp -d "${TMPDIR:-/tmp}/infoview-oracle.XXXXXX")" || exit 2
trap 'rm -rf "$work"' EXIT

status=0
differ=0
for name in "${names[@]}"; do
  src="$dir/$name"
  [ -f "$src" ] || { echo "regen.sh: no fixture $src" >&2; status=2; continue; }
  stored="$dir/${name%.lean}.steps.jsonl"
  stored_terms="$dir/${name%.lean}.terms.jsonl"
  if [ "$missing" -eq 1 ] && [ "$check" -eq 0 ] && [ -e "$stored" ] && [ -e "$stored_terms" ]; then
    echo "skip $name (recorded)"
    continue
  fi
  fresh="$work/${name%.lean}.steps.jsonl"
  fresh_terms="$work/${name%.lean}.terms.jsonl"
  LEAN_SYSROOT="$prefix" "$OXILEAN_LEAN_BIN" --run "$recorder" "$src" "$fresh_terms" > "$fresh" 2> "$work/stderr"
  rc=$?
  if [ "$rc" -eq 75 ] || [ "$rc" -eq 137 ]; then
    echo "regen.sh: $name: memory guard exit $rc; stopping" >&2
    cat "$work/stderr" >&2
    exit "$rc"
  fi
  if [ "$rc" -ne 0 ]; then
    echo "regen.sh: $name: recorder exit $rc" >&2
    cat "$work/stderr" >&2
    status=3
    continue
  fi
  if [ "$check" -eq 1 ]; then
    for pair in "$fresh|$stored" "$fresh_terms|$stored_terms"; do
      f="${pair%%|*}"; st="${pair#*|}"
      if [ ! -e "$st" ]; then
        echo "MISSING $name: no stored $(basename "$st")"
        differ=1
      elif cmp -s "$f" "$st"; then
        echo "same    $(basename "$st")"
      else
        echo "DIFFERS $(basename "$st")"
        diff "$st" "$f" | sed -n '1,20p'
        differ=1
      fi
    done
  else
    mv "$fresh" "$stored" || { status=2; continue; }
    mv "$fresh_terms" "$stored_terms" || { status=2; continue; }
    echo "wrote   ${name%.lean}.steps.jsonl ($(wc -l < "$stored" | tr -d ' ') lines), ${name%.lean}.terms.jsonl ($(wc -l < "$stored_terms" | tr -d ' ') lines)"
  fi
done

[ "$status" -ne 0 ] && exit "$status"
[ "$differ" -ne 0 ] && exit 1
exit 0
