#!/bin/bash
# Gates G-1 (every list reproduced byte-identically by its script), G-2 (counts and cross-checks, the three
# readings of gatekeeper GK-23), G-3 (the split) and G-4 (the simulation from a clean copy of its inputs, one
# command) of wave E0 step 4, and the no-built-in-location check of the scripts (user decision 4).
# The faults are planted_faults_gs.py and sim/planted_faults_sim.py.
# usage: run_gates.sh OUT_DIR               (writes only below OUT_DIR)
# Environment (every input path; no location is built in):
#   OXILEAN_CORPUS_LISTS the pinned lists to compare with: gs/, gs-r2/, work/, h1/, h1-sample/, sim/inputs/, sim/out/
#   OXILEAN_LEAN_LIB    the toolchain's lib/lean           OXILEAN_LEAN_SRC    Lean's source root (src/lean)
#   OXILEAN_LEAN_TESTS  the tests/ directory of Lean's source repository at the pinned tag
#   OXILEAN_LIBRARY     the Init dump of part 1b           OXILEAN_TREES       the G-S trees of part 1h
#   OXILEAN_MACROS      the macro census of part 1e        OXILEAN_ROUTE2      the hash gate's route-2 name lists
#   OXILEAN_GUARD       optional command prefix for the heavy passes (e.g. a memory guard and its limit)
#   OXILEAN_STD_LIBRARY optional: Std's layered dump; then gs-r2/ (design D5) is reproduced too, from it and
#   OXILEAN_COPY_HASHES_INIT, OXILEAN_COPY_HASHES_STD (check_const_hash.py --hash-rows-out of each dump)
# The dummy salts below are made up for this test; the real salt is never seen here.
set -u
[ $# -eq 1 ] || { sed -n '2,16p' "$0" | sed 's/^# \{0,1\}//' >&2; exit 2; }
for v in OXILEAN_CORPUS_LISTS OXILEAN_LEAN_LIB OXILEAN_LEAN_SRC OXILEAN_LEAN_TESTS OXILEAN_LIBRARY OXILEAN_TREES OXILEAN_MACROS OXILEAN_ROUTE2; do [ -n "${!v:-}" ] || { sed -n '2,16p' "$0" | sed 's/^# \{0,1\}//' >&2; exit 2; }; done
HERE="$(cd "$(dirname "$0")" && pwd)"
W="$1"
D="$OXILEAN_CORPUS_LISTS"
# shellcheck disable=SC2206 # the guard is a command and its arguments
GUARD=(${OXILEAN_GUARD:-})
G=${GUARD[@]+"${GUARD[@]}"}
LIBRARY="$OXILEAN_LIBRARY"; TREES="$OXILEAN_TREES"; LEAN_LIB="$OXILEAN_LEAN_LIB"; LEAN_SRC="$OXILEAN_LEAN_SRC"
rm -rf "$W"; mkdir -p "$W"
bad=0
pass() { echo "PASS  $1"; }
fail() { echo "FAIL  $1"; bad=1; }

# ---- G-1: the candidate lists of Init and Std, from scratch into a second directory
"$HERE/run_gs.sh" "$W" > "$W/run_gs.log" 2>&1 || fail "run_gs.sh"
for f in modules.tsv declarations.tsv exclusions.tsv notes.tsv macro_commands.tsv facts.json; do
  if cmp -s "$D/gs/$f" "$W/gs/$f"; then pass "G-1 gs/$f reproduced byte-identically"; else fail "G-1 gs/$f differs"; fi
done
for f in olean-consts.tsv std-consts.tsv attr-entries.tsv olean-consts.tsv.order; do
  if cmp -s "$D/work/$f" "$W/work/$f"; then pass "G-1 work/$f reproduced byte-identically"; else fail "G-1 work/$f differs"; fi
done
# the lists of design ecp-e0r2-stddesign D5: Std's rows and ranges from Std's layered dump (gs-r2/)
if [ -n "${OXILEAN_STD_LIBRARY:-}" ]; then
  mkdir -p "$W/gs-r2"
  $G python3 -I "$HERE/build_gs_lists.py" --library "$LIBRARY" --std-library "$OXILEAN_STD_LIBRARY" \
    --copy-hashes "$OXILEAN_COPY_HASHES_INIT" --copy-hashes "$OXILEAN_COPY_HASHES_STD" --trees "$TREES" \
    --src-lean "$LEAN_SRC" --attr-entries "$W/work/attr-entries.tsv" --d15 "$HERE/d15_oos.tsv" \
    --out "$W/gs-r2" > "$W/gs-r2.log" 2>&1 || fail "gs-r2 build"
  for f in modules.tsv declarations.tsv exclusions.tsv notes.tsv macro_commands.tsv facts.json; do
    if cmp -s "$D/gs-r2/$f" "$W/gs-r2/$f"; then pass "G-1 gs-r2/$f reproduced byte-identically"; else fail "G-1 gs-r2/$f differs"; fi
  done
fi

# ---- G-2: counts against the expectations written before the first run (check_gs.py), the literal prelude reading
# (built here, so its count does not depend on an earlier builder), the reader against the dump, and the two second
# routes (.ilean positions, grind attribute by kind-name prefix)
mkdir -p "$W/lit/gs"
$G python3 -I "$HERE/build_gs_lists.py" --library "$LIBRARY" --trees "$TREES" \
  --src-lean "$LEAN_SRC" --lean-lib "$LEAN_LIB" \
  --std-consts "$W/work/std-consts.tsv" --attr-entries "$W/work/attr-entries.tsv" --d15 "$HERE/d15_oos.tsv" \
  --prelude-reading literal --out "$W/lit/gs" > "$W/lit.log" 2>&1 || fail "literal prelude build"
python3 -I "$HERE/module_readings.py" --gs "$D/gs" --json "$W/readings.json" > "$W/readings.txt" 2>&1 \
  || fail "module_readings.py"
cat "$W/readings.txt"
$G python3 -I "$HERE/check_gs.py" --gs "$D/gs" --literal-gs "$W/lit/gs" --readings-json "$W/readings.json" \
  --macros-tsv "$OXILEAN_MACROS/macro-sources.tsv" > "$W/check_gs.txt" 2>&1
if tail -1 "$W/check_gs.txt" | grep -q "RESULT PASS"; then pass "G-2 check_gs.py (expected numbers, the three readings, identities, exact macro and tactic cross-checks)"; else fail "G-2 check_gs.py"; fi
$G python3 -I "$HERE/check_olean_reader.py" --library "$LIBRARY" --reader-out "$W/work/olean-consts.tsv" \
  --std-names "$OXILEAN_ROUTE2/std-dir.txt" --init-names "$OXILEAN_ROUTE2/init-dir.txt" \
  ${OXILEAN_STD_LIBRARY:+--std-library "$OXILEAN_STD_LIBRARY"} > "$W/check_reader.txt" 2>&1
if tail -1 "$W/check_reader.txt" | grep -q "RESULT PASS"; then pass "G-2 olean_reader.py equals the dump on Init, route 2 on Std"; else fail "G-2 check_olean_reader.py"; fi
$G python3 -I "$HERE/check_attribution.py" --library "$LIBRARY" --lean-lib "$LEAN_LIB" \
  --src-lean "$LEAN_SRC" > "$W/check_attribution.txt" 2>&1 && pass "G-2 .ilean positions equal decl_range on Init" || fail "G-2 check_attribution.py"
$G python3 -I "$HERE/check_grind_attribute.py" --trees "$TREES" --gs "$D/gs" \
  --src-lean "$LEAN_SRC" > "$W/check_grind.txt" 2>&1 && pass "G-2 grind-attribute count by kind-name prefix equals the derived one" || fail "G-2 check_grind_attribute.py"

# ---- G-1: the census of Lean's own tests
mkdir -p "$W/h1"
$G python3 -I "$HERE/h1_census.py" --tests "$OXILEAN_LEAN_TESTS" --out "$W/h1" \
  --sample-trees "$D/h1-sample" > "$W/h1.log" 2>&1 || fail "h1_census.py"
for f in files.txt files-elab_fail.txt census.tsv summary.tsv funnel.tsv header-check.txt; do
  if cmp -s "$D/h1/$f" "$W/h1/$f"; then pass "G-1 h1/$f reproduced byte-identically"; else fail "G-1 h1/$f differs"; fi
done

# ---- G-1/G-4: the simulation's generated input, then the simulation from a clean copy of its inputs
if cmp -s "$D/sim/inputs/macro_census.tsv" "$OXILEAN_MACROS/census.tsv"; then
  pass "G-1 sim/inputs/macro_census.tsv is the census of part 1e"; else fail "G-1 sim/inputs/macro_census.tsv differs from the census"; fi
$G python3 -I "$HERE/sim/macro_features.py" --census "$D/sim/inputs/macro_census.tsv" \
  --trees "$TREES" --out "$W/macro_expansions.tsv" > "$W/macro_features.log" 2>&1 || fail "macro_features.py"
if cmp -s "$D/sim/inputs/macro_expansions.tsv" "$W/macro_expansions.tsv"; then
  pass "G-1 sim/inputs/macro_expansions.tsv reproduced from the trees"; else fail "G-1 macro_expansions.tsv differs"; fi
mkdir -p "$W/sim-clean"
cp -R "$D/sim/inputs" "$W/sim-clean/inputs"
cp "$HERE/sim/simulate_rev.py" "$W/sim-clean/"
( cd "$W/sim-clean" && python3 -I simulate_rev.py --inputs inputs --out out > run.log 2>&1 ) || fail "G-4 simulate_rev.py from a clean copy"
for f in counts.tsv changes.tsv margins.tsv macro_features.tsv predicted.json summary.json; do
  if cmp -s "$D/sim/out/$f" "$W/sim-clean/out/$f"; then pass "G-4 sim/out/$f reproduced from a clean copy"; else fail "G-4 sim/out/$f differs"; fi
done

# ---- G-3: the split (stable, salt dependent, refuses without the variable), dummy salts only
S="$W/split"; mkdir -p "$S"
run_split() {  # salt dir
  OXILEAN_SEAL_SALT="$1" python3 -I "$HERE/split_corpus.py" --modules "$D/gs/modules.tsv" \
    --declarations "$D/gs/declarations.tsv" --h1-list "$D/h1/files.txt" \
    --out-dev "$2/dev" --out-sealed "$2/sealed" > "$2.stdout" 2>&1
}
run_split "dummy-salt-alpha-0001" "$S/a1" || fail "split run a1"
run_split "dummy-salt-alpha-0001" "$S/a2" || fail "split run a2"
run_split "dummy-salt-beta-0002" "$S/b" || fail "split run b"
for f in dev/dev-modules.tsv dev/dev-declarations.tsv dev/dev-h1.txt sealed/sealed-modules.tsv sealed/sealed-declarations.tsv sealed/sealed-h1.txt; do
  if cmp -s "$S/a1/$f" "$S/a2/$f"; then pass "G-3 stable: $f identical in two runs of one salt"; else fail "G-3 $f differs between runs of one salt"; fi
  if cmp -s "$S/a1/$f" "$S/b/$f"; then fail "G-3 $f identical under two salts"; else pass "G-3 salt dependent: $f differs under another salt"; fi
done
env -u OXILEAN_SEAL_SALT python3 -I "$HERE/split_corpus.py" --modules "$D/gs/modules.tsv" \
  --declarations "$D/gs/declarations.tsv" --out-dev "$S/u/dev" --out-sealed "$S/u/sealed" > "$S/u.out" 2>&1
rc=$?; if [ $rc -ne 0 ] && [ ! -e "$S/u/dev" ]; then pass "G-3 refuses without the variable (exit $rc, nothing written)"; else fail "G-3 ran without the variable"; fi
OXILEAN_SEAL_SALT="" python3 -I "$HERE/split_corpus.py" --modules "$D/gs/modules.tsv" \
  --declarations "$D/gs/declarations.tsv" --out-dev "$S/e/dev" --out-sealed "$S/e/sealed" > "$S/e.out" 2>&1
rc=$?; if [ $rc -ne 0 ] && [ ! -e "$S/e/dev" ]; then pass "G-3 refuses an empty variable (exit $rc, nothing written)"; else fail "G-3 ran with an empty variable"; fi
if grep -rl "dummy-salt" "$S/a1" "$S/a1.stdout" "$S/b" > /dev/null 2>&1; then fail "G-3 the salt appears in an output"; else pass "G-3 the salt appears in no output or stdout"; fi
cat "$S/a1.stdout"

# ---- no built-in location in the scripts (user decision 4), with its planted fault
# every script of corpus/ and of the gate directory beside it (tools/elab-core-gates); not checked:
# check_no_paths.py itself (it names the patterns)
CHECKED=()
while IFS= read -r f; do
  case "$f" in */check_no_paths.py) continue ;; esac
  CHECKED+=("$HERE/../$f")
done < <(cd "$HERE/.." && find corpus gate -type f \( -name '*.py' -o -name '*.sh' \) \
           -not -path '*/__pycache__/*' | LC_ALL=C sort)
if python3 -I "$HERE/check_no_paths.py" --list "${CHECKED[@]}" > "$W/no_paths.txt" 2>&1; then
  pass "no built-in location in ${#CHECKED[@]} scripts"; else fail "a script has a built-in location (no_paths.txt)"; fi
mkdir -p "$W/no-paths-fault"
{ cat "$HERE/module_readings.py"; printf '# planted: %s/work/x\n' '~'; } > "$W/no-paths-fault/a.py"
if python3 -I "$HERE/check_no_paths.py" "$W/no-paths-fault/a.py" > "$W/no_paths_fault.txt" 2>&1; then
  fail "planted fault: a machine path was not found"; else pass "planted fault: a machine path is found"; fi
echo "---"
if [ $bad -eq 0 ]; then echo "ALL GATES PASS"; else echo "SOME GATE FAILED"; fi
exit $bad
