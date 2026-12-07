#!/bin/bash
# run.sh: build and run the library dump (and its probe), one Lean process at a time, each under the
# machine's memory guard. The record types are documented in RECORDS.md.
#
# Environment (no location is built into the tool):
#   OXILEAN_LEAN_SYSROOT   required: the pinned Lean toolchain (v4.37.0-rc1), the directory that
#                          holds bin/lean, bin/lake and lib/lean (with libLeanExport.a)
#   OXILEAN_LEAN_GUARD     required: the command that runs ONE Lean process under the memory
#                          watchdog and the machine-wide Lean lock; it is called as
#                          `$OXILEAN_LEAN_GUARD <limit_mb> <command> [args…]`
#   OXILEAN_LEAN_LIMIT_MB  the memory limit per process (default 4000)
#   OXILEAN_LEAN_TIME_LOG  optional: a file that gets one line per process
#                          (`<date>\t<what>\t<limit>\t<exit>\t<seconds>\t<peak RSS bytes>\t<mem>`,
#                          mem = `kern.memorystatus_level/kern.memorystatus_vm_pressure_level`
#                          read just before the start)
#
# ROOT below is the library's root module (`Init`, `Std`, ...); nothing in the tool assumes one.
# BASE_DIR… (optional, lowest library first) are the dump directories of the libraries below ROOT
# (a layered dump, RECORDS.md section 3: Std's base is Init's dump). The dump then holds ROOT's own
# modules only and names its bases in OUT_DIR/bases.tsv; the probe imports the bases' roots first
# (`--base-root`), so that its environment is the dump's.
# Usage:
#   ./run.sh build                       # lake build (.lake/build/bin/librarydump, libraryprobe)
#   ./run.sh leanexport-ref DUMP_DIR OUT_DIR  # LeanExport's own default export of the dump's
#                                        # constant list (OUT_DIR/names.txt, leanexport-default.ndjson):
#                                        # the reference of the writer's strip mode (GK-1 (d));
#                                        # the root is read from DUMP_DIR/root-module.txt
#   ./run.sh probe GATE_DIR ROOT [BASE_DIR…]  # part 1a: the probe at the three levels, the constant
#                                        # hashes (GATE_DIR/const-hash/LEVEL.tsv), the level
#                                        # check (writes expected-tables.*.tsv and the 1a files)
#                                        # and the second-route table values (values.*, state.*,
#                                        # docs.* for check_table_values.py / check_docs.py)
#   ./run.sh probe-values GATE_DIR ROOT [BASE_DIR…]  # that last step alone (GATE_DIR/values/; the limit is
#                                        # OXILEAN_LEAN_VALUES_LIMIT_MB, default 8000)
#   ./run.sh probe-headers OUT_DIR [LIST] [DUMP_DIR [BASE_DIR…]]  # the loader gate's reference (GK-6 (4)): the
#                                        # probe's `header` mode once per line of LIST (default
#                                        # gates/headers/headers.tsv: name, header file, server),
#                                        # writing OUT_DIR/<name>.{modules,hash,excluded,summary}.tsv;
#                                        # with DUMP_DIR also the dump's own exported import (every
#                                        # module of the bases' and then DUMP_DIR's modules.txt
#                                        # as `public import`, prelude)
#                                        # as dump-exported and dump-server. A header whose
#                                        # summary exists is skipped (resumable).
#   ./run.sh dump OUT_DIR ROOT [BASE_DIR…]  # part 1b: private, exported, then server level, then
#                                        # OUT_DIR/MANIFEST.tsv (SHA-256, lines, bytes, gzip bytes)
#   ./run.sh dump-level LEVEL OUT_DIR ROOT [BASE_DIR…]  # one level only (exported and server need the private
#                                        # files; server checks its declarations against exported)
#   ./run.sh manifest DUMP_DIR           # DUMP_DIR/MANIFEST.tsv alone (after dump-level runs)
#   OXILEAN_PROBE_MODULE                 # the module of the probe's level check (default: the
#                                        # root itself, the last line of GATE_DIR/init-modules.txt)
# Exit codes: the tool's own (7: the bases' modules are not the exact prefix of the environment's
# module list); 8 when OUT_DIR/bases.tsv (written after the private level) differs from the bases
# given to the exported or server level; 6 when the server level's declarations differ from the exported
# level's; 5 when a Lean process printed a PANIC (LeanExport panics on a
# missing constant and goes on, so the exit code alone does not show it); the guard's (137 killed
# by the watchdog, 75 no room or the Lean lock was not free). Never loop over files or
# environments inside one process: an imported environment is never freed.
set -u
here="$(cd "$(dirname "$0")" && pwd)"
: "${OXILEAN_LEAN_SYSROOT:?set OXILEAN_LEAN_SYSROOT to the pinned Lean toolchain}"
: "${OXILEAN_LEAN_GUARD:?set OXILEAN_LEAN_GUARD to the memory-guard wrapper (one Lean job at a time)}"
limit="${OXILEAN_LEAN_LIMIT_MB:-4000}"
export PATH="$OXILEAN_LEAN_SYSROOT/bin:$PATH"
export LEAN_SYSROOT="$OXILEAN_LEAN_SYSROOT"
export LEAN_PATH="$OXILEAN_LEAN_SYSROOT/lib/lean"
dump_bin="$here/.lake/build/bin/librarydump"
probe_bin="$here/.lake/build/bin/libraryprobe"
# rewriteManualLinks reads LEAN_MANUAL_ROOT (Lean/DocString/Links.lean): fixed for every process
# so that doc texts do not depend on the caller's environment (the docs gate records the root)
export LEAN_MANUAL_ROOT="${OXILEAN_LEAN_MANUAL_ROOT:-https://lean-lang.org/doc/reference/latest/}"
# root_text DUMP_DIR: the root module's name text from DUMP_DIR/root-module.txt
root_text() {
  python3 -I -c 'import json,sys; print(".".join(str(c) for c in json.loads(open(sys.argv[1]).readline())))' "$1/root-module.txt"
}

# bases_tsv BASE_DIR…: the pin of the bases (RECORDS.md section 1): root key, module count, the
# SHA-256 of modules.txt and of MANIFEST.tsv, one line per base, lowest first
bases_tsv() {
  printf 'root\tmodules\tmodules_sha256\tmanifest_sha256\n'
  local b
  for b in "$@"; do
    [ -f "$b/root-module.txt" ] && [ -f "$b/modules.txt" ] && [ -f "$b/MANIFEST.tsv" ] || {
      echo "base $b: root-module.txt, modules.txt and MANIFEST.tsv required" >&2; return 2; }
    printf '%s\t%s\t%s\t%s\n' "$(head -n 1 "$b/root-module.txt")" "$(wc -l < "$b/modules.txt" | tr -d ' ')" \
      "$(shasum -a 256 "$b/modules.txt" | cut -d' ' -f1)" "$(shasum -a 256 "$b/MANIFEST.tsv" | cut -d' ' -f1)"
  done
}

# base_args FLAG BASE_DIR…: `FLAG DIR` per base (dump) or `FLAG ROOT` (probe, FLAG --base-root)
base_args() {
  local flag="$1"; shift
  local b
  for b in "$@"; do
    if [ "$flag" = --base ]; then printf '%s\n%s\n' --base "$b"
    else printf '%s\n%s\n' "$flag" "$(root_text "$b")"; fi
  done
}

# guarded <what> <log-prefix> <command…>: one guarded process, timed, logged; stdout and stderr to
# <log-prefix>.out / .err; a PANIC line on stderr turns a zero exit into 5
guarded() {
  local what="$1" logp="$2"; shift 2
  local tf; tf="$(mktemp "${TMPDIR:-/tmp}/ld-time.XXXXXX")"
  local mem; mem="$(sysctl -n kern.memorystatus_level kern.memorystatus_vm_pressure_level 2>/dev/null | paste -sd/ -)"
  local t0; t0="$(date +%s)"
  "$OXILEAN_LEAN_GUARD" "$limit" /usr/bin/time -l -o "$tf" "$@" > "$logp.out" 2> "$logp.err"
  local rc=$?
  local t1; t1="$(date +%s)"
  local rss; rss="$(awk '/maximum resident set size/ {print $1}' "$tf" 2>/dev/null)"
  rm -f "$tf"
  if [ $rc -eq 0 ] && grep -q '^PANIC' "$logp.err"; then
    echo "PANIC in $what (see $logp.err)" >&2
    rc=5
  fi
  if [ -n "${OXILEAN_LEAN_TIME_LOG:-}" ]; then
    printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\n' "$(date '+%Y-%m-%dT%H:%M:%S')" "$what" "$limit" "$rc" \
      "$((t1 - t0))" "${rss:-?}" "${mem:-?}" >> "$OXILEAN_LEAN_TIME_LOG"
  fi
  printf '%s\texit=%s\tseconds=%s\tpeak_rss=%s\n' "$what" "$rc" "$((t1 - t0))" "${rss:-?}"
  return $rc
}

# manifest <dir>: SHA-256, lines, bytes and gzip -9 bytes of every output file, sorted by path
manifest() {
  local dir="$1"
  ( cd "$dir" || exit 2
    printf 'path\tsha256\tlines\tbytes\tgzip9_bytes\n'
    find . -type f \( -name '*.ndjson' -o -name '*.jsonl' -o -name '*.tsv' -o -name 'modules.txt' -o -name 'root-module.txt' \) \
      ! -name MANIFEST.tsv ! -path './logs/*' | LC_ALL=C sort | while read -r f; do
      p="${f#./}"
      printf '%s\t%s\t%s\t%s\t%s\n' "$p" "$(shasum -a 256 "$p" | cut -d' ' -f1)" \
        "$(wc -l < "$p" | tr -d ' ')" "$(wc -c < "$p" | tr -d ' ')" "$(gzip -9 -c "$p" | wc -c | tr -d ' ')"
    done ) > "$dir/MANIFEST.tsv.tmp" && mv "$dir/MANIFEST.tsv.tmp" "$dir/MANIFEST.tsv"
}

case "${1:-}" in
  build)
    cd "$here" || exit 2
    mkdir -p "$here/.lake"
    guarded "lake build" "$here/.lake/build-log" "$OXILEAN_LEAN_SYSROOT/bin/lake" build
    ;;
  leanexport-ref)
    dump="$2"; out="$3"; mkdir -p "$out"
    root="$(root_text "$dump")" || exit 2
    python3 -I "$here/gates/leanexport_names.py" "$dump" "$out/names.txt" || exit $?
    guarded "probe leanexport" "$out/leanexport" \
      "$probe_bin" leanexport --root "$root" --names "$out/names.txt" --out "$out/leanexport-default.ndjson" || exit $?
    ;;
  probe)
    gate="$2"; root="${3:?probe GATE_DIR ROOT [BASE_DIR…]}"; shift 3; mkdir -p "$gate/probe-logs"
    [ -x "$probe_bin" ] || { echo "build first: $probe_bin" >&2; exit 2; }
    bargs=(); while IFS= read -r a; do bargs+=("$a"); done < <(base_args --base-root "$@")
    himports=(); for ((k = 1; k < ${#bargs[@]}; k += 2)); do himports+=(--import "${bargs[$k]}"); done
    guarded "probe tables private" "$gate/probe-logs/tables-private" \
      "$probe_bin" tables --level private --root "$root" ${bargs[@]+"${bargs[@]}"} --out "$gate" || exit $?
    guarded "probe tables exported" "$gate/probe-logs/tables-exported" \
      "$probe_bin" tables --level exported --root "$root" --modules "$gate/init-modules.txt" --out "$gate" || exit $?
    guarded "probe tables server" "$gate/probe-logs/tables-server" \
      "$probe_bin" tables --level server --root "$root" --modules "$gate/init-modules.txt" --out "$gate" || exit $?
    # structural hashes of every constant (GK-2), at the dump's imports
    guarded "probe hash private" "$gate/probe-logs/hash-private" \
      "$probe_bin" hash ${himports[@]+"${himports[@]}"} --import "$root" --out "$gate/const-hash/private.tsv" || exit $?
    for l in exported server; do
      guarded "probe hash $l" "$gate/probe-logs/hash-$l" \
        "$probe_bin" hash --level "$l" --modules "$gate/init-modules.txt" --out "$gate/const-hash/$l.tsv" || exit $?
    done
    probe_module="${OXILEAN_PROBE_MODULE:-$(python3 -I -c 'import json,sys; print(".".join(str(c) for c in json.loads(open(sys.argv[1]).read().splitlines()[-1])))' "$gate/init-modules.txt")}"
    for l in exported private; do
      guarded "probe level $probe_module $l" "$gate/probe-logs/level-$l" \
        "$probe_bin" level --module "$probe_module" --level "$l" \
        --out "$gate/level-check.$probe_module.$l.tsv" || exit $?
    done
    "$0" probe-values "$gate" "$root" "$@" || exit $?
    ;;
  probe-values)
    # the second route of the value gate (GK-3) and the docstring reference (GK-8 (2)); each run
    # imports the environment and reads every module's .olean parts once more: the larger limit
    gate="$2"; root="${3:?probe-values GATE_DIR ROOT [BASE_DIR…]}"; shift 3; mkdir -p "$gate/probe-logs" "$gate/values"
    [ -x "$probe_bin" ] || { echo "build first: $probe_bin" >&2; exit 2; }
    bargs=(); while IFS= read -r a; do bargs+=("$a"); done < <(base_args --base-root "$@")
    limit="${OXILEAN_LEAN_VALUES_LIMIT_MB:-8000}"
    guarded "probe values private" "$gate/probe-logs/values-private" \
      "$probe_bin" values --level private --root "$root" ${bargs[@]+"${bargs[@]}"} --out "$gate/values" || exit $?
    for l in exported server; do
      guarded "probe values $l" "$gate/probe-logs/values-$l" \
        "$probe_bin" values --level "$l" --root "$root" --modules "$gate/init-modules.txt" --out "$gate/values" || exit $?
    done
    guarded "probe docs private" "$gate/probe-logs/docs-private" \
      "$probe_bin" docs --level private --root "$root" ${bargs[@]+"${bargs[@]}"} --out "$gate/values" || exit $?
    guarded "probe docs server" "$gate/probe-logs/docs-server" \
      "$probe_bin" docs --level server --root "$root" --modules "$gate/init-modules.txt" --out "$gate/values" || exit $?
    ;;
  probe-headers)
    out="${2:?probe-headers OUT_DIR [LIST] [DUMP_DIR [BASE_DIR…]]}"; list="${3:-$here/gates/headers/headers.tsv}"
    dump="${4:-}"; mkdir -p "$out/probe-logs"
    hbases=(); [ "$#" -gt 4 ] && hbases=("${@:5}")
    [ -x "$probe_bin" ] || { echo "build first: $probe_bin" >&2; exit 2; }
    listdir="$(cd "$(dirname "$list")" && pwd)"
    runs="$(grep -v '^#' "$list" | awk -F'\t' -v d="$listdir" 'NF>=3 {print $1 "\t" d "/" $2 "\t" $3}')"
    if [ -n "$dump" ]; then
      mkdir -p "$out/inputs"
      python3 -I -c 'import json,sys
print("module\n\nprelude")
for f in sys.argv[1:]:
    for l in open(f):
        l = l.strip()
        if l:
            print("public import " + ".".join(str(c) for c in json.loads(l)))' \
        $(for b in ${hbases[@]+"${hbases[@]}"}; do printf '%s\n' "$b/modules.txt"; done) "$dump/modules.txt" \
        > "$out/inputs/dump-exported.lean" || exit 2
      runs="$runs"$'\n'"dump-exported"$'\t'"$out/inputs/dump-exported.lean"$'\t'"0"
      runs="$runs"$'\n'"dump-server"$'\t'"$out/inputs/dump-exported.lean"$'\t'"1"
    fi
    while IFS=$'\t' read -r name file server; do
      [ -z "$name" ] && continue
      if [ -f "$out/$name.summary.tsv" ]; then echo "skip $name"; continue; fi
      flag=""; [ "$server" = 1 ] && flag="--server"
      guarded "probe header $name" "$out/probe-logs/header-$name" \
        "$probe_bin" header --text "$file" --out "$out/$name" $flag || exit $?
    done <<< "$runs"
    ;;
  dump-level)
    lvl="$2"; out="$3"; root="${4:?dump-level LEVEL OUT_DIR ROOT [BASE_DIR…]}"; shift 4; mkdir -p "$out/logs"
    [ -x "$dump_bin" ] || { echo "build first: $dump_bin" >&2; exit 2; }
    bargs=(); while IFS= read -r a; do bargs+=("$a"); done < <(base_args --base "$@")
    if [ "$lvl" != private ]; then
      # all three levels against the same base bytes: bases.tsv of the private run, recomputed
      if [ "$#" -gt 0 ]; then
        bases_tsv "$@" > "$out/bases.tsv.check" || exit 2
        if ! cmp -s "$out/bases.tsv.check" "$out/bases.tsv"; then
          echo "bases.tsv of $out differs from the bases given now (or is missing)" >&2; rm -f "$out/bases.tsv.check"; exit 8
        fi
        rm -f "$out/bases.tsv.check"
      elif [ -f "$out/bases.tsv" ]; then
        echo "$out has bases.tsv (a layered dump) but no base was given" >&2; exit 8
      fi
    fi
    if [ "$lvl" = exported ]; then
      guarded "dump exported" "$out/logs/dump-exported" \
        "$dump_bin" dump --level exported --root "$root" ${bargs[@]+"${bargs[@]}"} --modules "$out/modules.txt" --out "$out"
    elif [ "$lvl" = server ]; then
      guarded "dump server" "$out/logs/dump-server" \
        "$dump_bin" dump --level server --root "$root" ${bargs[@]+"${bargs[@]}"} --modules "$out/modules.txt" --out "$out" || exit $?
      # the server level's declarations are the exported level's: the same file, byte for byte
      if cmp -s "$out/$root.server.ndjson" "$out/$root.exported.ndjson"; then
        rm -f "$out/$root.server.ndjson"
      else
        echo "$root.server.ndjson differs from $root.exported.ndjson" >&2; exit 6
      fi
    else
      guarded "dump private" "$out/logs/dump-private" "$dump_bin" dump --level private --root "$root" \
        ${bargs[@]+"${bargs[@]}"} --out "$out" || exit $?
      if [ "$#" -gt 0 ]; then
        bases_tsv "$@" > "$out/bases.tsv.tmp" && mv "$out/bases.tsv.tmp" "$out/bases.tsv" || exit 2
      else
        rm -f "$out/bases.tsv"
      fi
    fi
    ;;
  dump)
    out="$2"; root="${3:?dump OUT_DIR ROOT [BASE_DIR…]}"; shift 3
    "$0" dump-level private "$out" "$root" "$@" || exit $?
    "$0" dump-level exported "$out" "$root" "$@" || exit $?
    "$0" dump-level server "$out" "$root" "$@" || exit $?
    manifest "$out"
    ;;
  manifest)
    # MANIFEST.tsv of a dump directory again (the last step of `dump`; for a dump made level by level)
    manifest "${2:?manifest DUMP_DIR}"
    ;;
  "")
    sed -n '2,/^set -u/p' "$0" | sed '$d'; exit 64
    ;;
  *)
    echo "unknown command $1" >&2; exit 64
    ;;
esac
