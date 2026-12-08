# Revised yardstick simulation for PLAN-elab-core.md (ecp-revision, 2026-12-06).
# Based on ../ecp-draft-b-work/simulate.py, with two corrections from the review:
#  F2: `for x in [a:b]` expands (Init/Data/Range/Basic.lean:74-78) to a structure instance with an omitted
#      defaulted field, so every command needing lib:forin-range also needs elab:structure-instance-lib
#      (structure instances over library structures, E11 without E24); it is scheduled with `do` (M4).
#  Order change: structural recursion (E19b, E20) is a parallel track of the simp waves, so it lands in M5;
#      equation lemmas and unfold stay in M6.
#  F9: calc (E12 calc part) depends only on M2 units, so elab:calc, lib:trans-calc, tac:calc move to M2.
# Usage: python3 -I simulate_rev.base.py ANALYSIS_JSON OUT_JSON   (the demand table; inputs/analysis.json is the
#   pinned copy; OUT_JSON gets the rows, the `simulate_rev.out.json` that macro_census.py --sim reads)
# (wave E0 round 2, user decision 4: the paths are arguments; the plan's copy read and wrote fixed locations;
#  nothing else changed)
import json, sys
if len(sys.argv) != 3:
    sys.stderr.write("usage: simulate_rev.base.py ANALYSIS_JSON OUT_JSON\n")
    sys.exit(2)
A = json.load(open(sys.argv[1]))
needs = {k: set(v) for k, v in A['needs'].items()}
for k, v in needs.items():
    if 'lib:forin-range' in v:
        v.add('elab:structure-instance-lib')
allfeat = set().union(*needs.values())
term = {'elab:anon-ctor','elab:show-from','elab:beta-defeq','elab:abbrev','elab:untyped-binder','elab:field-notation','elab:elim-motive','elab:synthetic-holes','elab:sorry','elab:tuple','elab:namespace-resolution','elab:cdot-fun','lib:sorry','lib:eq-rewrite','lib:other','elab:binrel'}
logic = term | {'tac:engine-proof-terms','tac:exact','tac:constructor','tac:seq-semicolon','tac:rfl','tac:cdot','tac:first',
  'tac:then-all','tac:case','tac:all_goals','tac:any_goals','tac:paren','tac:skip','tac:show','tac:specialize','tac:intro',
  'tac:intros','tac:apply','tac:assumption','tac:exfalso','tac:have','tac:refine','tac:try','tac:repeat','tac:next',
  'tac:exists','tac:left-right','tac:nested-by','tac:sorry','tac:error-recovery','tac:trivial'}
classes = {'elab:instance-search','lib:arith-classes','elab:binop','elab:numerals','elab:defeq-whnf',
  'kernel:nat-defs','lib:nat-lemmas','elab:bool-to-prop','elab:reducible-unfold-in-instances','tac:decide',
  'lib:decidable','elab:monad-lift'}
calc = {'elab:calc','lib:trans-calc','tac:calc'}
M = {}
M['M2'] = logic | classes | calc
M['M3'] = {'lib:aux-recursors','elab:match','tac:cases','tac:rcases','tac:obtain','tac:induction-with',
  'tac:rw','tac:contradiction','tac:cases-with','elab:fun-pattern-match','elab:literal-nk-patterns','elab:equation-def',
  'lib:option','lib:list'}
M['M4'] = {f for f in allfeat if f.startswith(('elab:do','lib:monad','lib:state','lib:forin','elab:string','lib:string'))} | {'elab:structure-instance-lib'}
M['M5'] = {'tac:simp','tac:simp-only','tac:simp-at','lib:omega-certificate','tac:omega','elab:structural-recursion'}
M['M6'] = {'elab:equation-lemmas','tac:unfold'}
M['M7'] = {'elab:inductive-decl','elab:structure-decl','elab:instance-decl','elab:deriving-Repr',
  'elab:deriving-DecidableEq','lib:inhabited-repr','elab:structure-instance','elab:dot-ctor'}
parse = {f for f in allfeat if f.startswith('parse:')}
met = set(parse); done = set()
def close():
    while True:
        for k in list(done):
            nm = k.split(':', 1)[1]
            if nm != '-': met.add('decl:' + nm)
        new = [k for k in needs if k not in done and needs[k] <= met]
        if not new: return
        done.update(new)
close()
print('start', len(done))
covered = set(parse); rows = []
for m in M:
    met |= M[m]; covered |= M[m]; before = set(done); close()
    added = sorted(k.split(':', 1)[1] + '@' + k[:3] for k in done - before)
    rows.append((m, len(done), added))
    print(f'{m:4s} {len(done):3d}  +{len(done-before):2d}  {added}')
left = {f for f in allfeat if not f.startswith('decl:')} - covered
print('features not in any milestone:', sorted(left))
print('not complete:', sorted(k for k in needs if k not in done))
json.dump({'rows': rows}, open(sys.argv[2], 'w'), indent=1)
