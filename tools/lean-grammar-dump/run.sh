#!/bin/bash
# run.sh: build and run the grammar dump tool (format 2), one Lean process at a time, each under
# the machine's memory guard. The format is the rustdoc of `oxilean_syntax::grammar`.
#
# Environment (no location is built into the tool):
#   OXILEAN_LEAN_SYSROOT   required: the pinned Lean toolchain (v4.37.0-rc1), the directory that
#                          holds bin/lean, bin/lake and lib/lean
#   OXILEAN_LEAN_GUARD     required: the command that runs ONE Lean process under the memory
#                          watchdog and the machine-wide Lean lock; it is called as
#                          `$OXILEAN_LEAN_GUARD <limit_mb> <command> [args…]`
#   OXILEAN_LEAN_LIMIT_MB  the memory limit per process (default 4000)
#   OXILEAN_LEAN_PACKAGES  optional: colon-separated `.lake/build/lib/lean` directories of the
#                          packages whose modules are imported (Mathlib's dependencies, Mathlib);
#                          prepended to LEAN_PATH
#   OXILEAN_LEAN_TIME_LOG  optional: a file that gets one line per process
#                          (`<date>\t<what>\t<limit>\t<exit>\t<seconds>\t<peak RSS bytes>\t<mem>`,
#                          mem = `kern.memorystatus_level/kern.memorystatus_vm_pressure_level`
#                          read just before the start; older rows have no mem column)
#
# Usage:
#   ./run.sh build                                  # lake build (the binary .lake/build/bin/grammardump)
#   ./run.sh env --import Lean,Lake --out OUT/core.jsonl --prims primitives.txt --tag core
#   ./run.sh order --import Lean,Lake --dump OUT/core.jsonl --out CHECK/order.tsv
#   ./run.sh stokens --import Lean,Lake --out CHECK/stokens.tsv
#   ./run.sh summaries --out ROOT --prims primitives.txt   # primitives.tsv, opaque.tsv, categories.tsv
#   ./run.sh builtintokens --out OUT/core.builtin-tokens.txt
#       the token table Lean.Parser.parseHeader starts from (getTokenTable of mkEmptyEnvironment)
#   ./run.sh ptyped --import Lean,Lake --out ROOT/checks/ptyped-core.tsv --prims primitives.txt [--exclude-modules L]
#       every parser-typed constant (result Parser/TrailingParser/ParserDescr/TrailingParserDescr)
#       with its class; tests/dump_v2.rs requires a record, a primitive or a constructor for each
#   ./run.sh signatures --import Lean,Lake --out OUT/core.signatures.jsonl --prims primitives.txt
#       the binders of every Parser/TrailingParser-valued constant, with optParam defaults walked
#       as data and autoParam tactics (GD/Signatures.lean); shipped as data/core.signatures.jsonl
#   ./run.sh file --src DIR --out OUT/local --prims primitives.txt [--no-mathlib-options] REL.lean
#   ./run.sh batch LIST OUT_DIR LOG [file-mode args…]
#       one process per line of LIST (`<src dir>\t<rel path>[\t<extra args…>]`), skipping files
#       whose output exists; one line per file in LOG.
# Exit codes: the tool's own (3: the dump has subterms outside the v2 vocabulary); the guard's
# (137 killed by the watchdog, 75 no room or the Lean lock was not free). Never loop over files
# inside one process: an imported environment is never freed.
set -u
here="$(cd "$(dirname "$0")" && pwd)"
: "${OXILEAN_LEAN_SYSROOT:?set OXILEAN_LEAN_SYSROOT to the pinned Lean toolchain}"
: "${OXILEAN_LEAN_GUARD:?set OXILEAN_LEAN_GUARD to the memory-guard wrapper (one Lean job at a time)}"
limit="${OXILEAN_LEAN_LIMIT_MB:-4000}"
export PATH="$OXILEAN_LEAN_SYSROOT/bin:$PATH"
export LEAN_SYSROOT="$OXILEAN_LEAN_SYSROOT"
lean_path="$OXILEAN_LEAN_SYSROOT/lib/lean"
if [ -n "${OXILEAN_LEAN_PACKAGES:-}" ]; then lean_path="$OXILEAN_LEAN_PACKAGES:$lean_path"; fi
export LEAN_PATH="$lean_path"
bin="$here/.lake/build/bin/grammardump"

# guarded <what> <command…>: one guarded process, timed, logged
guarded() {
  local what="$1"; shift
  local tf; tf="$(mktemp "${TMPDIR:-/tmp}/gd-time.XXXXXX")"
  # free-memory level (%) and pressure level (1 = normal) just before the start (macOS sysctl)
  local mem; mem="$(sysctl -n kern.memorystatus_level kern.memorystatus_vm_pressure_level 2>/dev/null | paste -sd/ -)"
  local t0; t0="$(date +%s)"
  "$OXILEAN_LEAN_GUARD" "$limit" /usr/bin/time -l -o "$tf" "$@"
  local rc=$?
  local t1; t1="$(date +%s)"
  local rss; rss="$(awk '/maximum resident set size/ {print $1}' "$tf" 2>/dev/null)"
  rm -f "$tf"
  if [ -n "${OXILEAN_LEAN_TIME_LOG:-}" ]; then
    printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\n' "$(date '+%Y-%m-%dT%H:%M:%S')" "$what" "$limit" "$rc" \
      "$((t1 - t0))" "${rss:-?}" "${mem:-?}" >> "$OXILEAN_LEAN_TIME_LOG"
  fi
  return $rc
}

case "${1:-}" in
  build)
    cd "$here" || exit 2
    guarded "lake build" "$OXILEAN_LEAN_SYSROOT/bin/lake" build
    ;;
  batch)
    list="$2"; out="$3"; log="$4"; shift 4
    [ -x "$bin" ] || { echo "build first: $bin" >&2; exit 2; }
    mkdir -p "$out"
    while IFS=$'\t' read -r src rel extra; do
      [ -z "$src" ] && continue
      case "$src" in \#*) continue ;; esac
      target="$out/${rel%.lean}.jsonl"
      if [ -e "$target" ]; then printf 'SKIP\t%s\n' "$rel" >> "$log"; continue; fi
      # shellcheck disable=SC2086
      guarded "file $rel" "$bin" file --src "$src" --out "$out" "$@" $extra "$rel" >> "$log" 2>&1
      rc=$?
      printf 'EXIT\t%s\t%s\n' "$rel" "$rc" >> "$log"
      if [ $rc -eq 137 ] || [ $rc -eq 75 ]; then
        printf 'STOP\t%s\trc=%s (watchdog or no room): reported, not retried\n' "$rel" "$rc" >> "$log"
        exit $rc
      fi
    done < "$list"
    printf 'ALLDONE\n' >> "$log"
    ;;
  "")
    sed -n '2,40p' "$0"; exit 64
    ;;
  *)
    [ -x "$bin" ] || { echo "build first: $bin" >&2; exit 2; }
    guarded "grammardump $1" "$bin" "$@"
    ;;
esac
