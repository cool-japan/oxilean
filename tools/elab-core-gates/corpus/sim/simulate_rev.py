#!/usr/bin/env python3
"""The yardstick simulation of PLAN-elab-core.md, with the macro census of wave E0 (step 4d).

Usage (one command; every input is below the --inputs directory and pinned by its MANIFEST.sha256):
    python3 -I simulate_rev.py --inputs DIR --out DIR [--no-pin-check]

Base (`simulate_rev.base.py`, the plan's script of ecp-revision, 2026-12-06): the demand table `analysis.json`
(per command, the features it needs; written by hand in the tui-cov survey) and the milestone sets `M`
(which features each milestone provides).  A command is predicted to match at the first milestone whose
cumulative set provides every feature it needs (and every earlier command it depends on).  The base reproduces
the plan's 48 / 61 / 70 / 82 / 85 / 97; this script checks that first (the `base` self-check).

Extension (this wave): a macro that a command expands adds the features its expansion needs.
  - reached macros: `macro_census.tsv` (part 1e), columns class, syntax_kind, decl, reaching_commands (expansions
    kept in the info tree and expansions inside alternatives Lean undid, gatekeeper GK-7), declined_commands
    (commands where the macro was tried and declined) and the plan's D6 milestone for program macros.  The census columns `first_milestone` of that file were computed from the
    plan's simulation and are NOT read (that would feed the answer back in).
  - what a template or program macro's expansion needs: `macro_expansions.tsv` (macro_features.py, from the
    defining command's tree: the node kinds of the syntax it produces).  Each kind maps to a feature:
    tactic kinds through the base table's own tactic map (`analysis.json` `tkind`, inverted), the others through
    `kind_features_extra.tsv` (explicit, with a reason).  A kind with no row is an `unmapped` outcome: counted
    and listed, it adds nothing.  `-` rows are named non-features.
  - every command that reaches a template or program macro also needs `macro:engine` (plan E13/E14a, M2).
  - a program macro adds `macro-program:<syntax kind>` at the plan's D6 milestone (a Rust port keyed by its kind).
  - builtin macros (the `builtin_macro`s of Lean/Elab) and elaborator-recorded expansions add nothing: D6 lands them
    with the construct that uses them, which the base table already needs; they are counted per class.
  - `new_features.tsv`: the milestone of each feature introduced here, with its plan basis.

Outputs in --out: counts.tsv, predicted.json (per milestone, the commands predicted to match, cumulative),
margins.tsv (per command and added feature: its milestone and the slack to the command's own),
changes.tsv (every command whose milestone differs from the base, with the macro and feature that moved it),
macro_features.tsv (per macro: class, kinds, features, unmapped kinds), summary.json.  Deterministic.
"""
import argparse
import collections
import csv
import hashlib
import json
import os
import sys

ORDER = ["M2", "M3", "M4", "M5", "M6", "M7"]


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as fh:
        h.update(fh.read())
    return h.hexdigest()


def read_tsv(path):
    with open(path, encoding="utf-8", newline="") as fh:
        return list(csv.DictReader(fh, delimiter="\t"))


def base_milestones(needs):
    """The milestone sets of the base script (simulate_rev.base.py), unchanged."""
    term = {'elab:anon-ctor', 'elab:show-from', 'elab:beta-defeq', 'elab:abbrev', 'elab:untyped-binder',
            'elab:field-notation', 'elab:elim-motive', 'elab:synthetic-holes', 'elab:sorry', 'elab:tuple',
            'elab:namespace-resolution', 'elab:cdot-fun', 'lib:sorry', 'lib:eq-rewrite', 'lib:other', 'elab:binrel'}
    logic = term | {'tac:engine-proof-terms', 'tac:exact', 'tac:constructor', 'tac:seq-semicolon', 'tac:rfl',
                    'tac:cdot', 'tac:first', 'tac:then-all', 'tac:case', 'tac:all_goals', 'tac:any_goals',
                    'tac:paren', 'tac:skip', 'tac:show', 'tac:specialize', 'tac:intro', 'tac:intros', 'tac:apply',
                    'tac:assumption', 'tac:exfalso', 'tac:have', 'tac:refine', 'tac:try', 'tac:repeat', 'tac:next',
                    'tac:exists', 'tac:left-right', 'tac:nested-by', 'tac:sorry', 'tac:error-recovery',
                    'tac:trivial'}
    classes = {'elab:instance-search', 'lib:arith-classes', 'elab:binop', 'elab:numerals', 'elab:defeq-whnf',
               'kernel:nat-defs', 'lib:nat-lemmas', 'elab:bool-to-prop', 'elab:reducible-unfold-in-instances',
               'tac:decide', 'lib:decidable', 'elab:monad-lift'}
    calc = {'elab:calc', 'lib:trans-calc', 'tac:calc'}
    allfeat = set().union(*needs.values())
    m = {}
    m['M2'] = logic | classes | calc
    m['M3'] = {'lib:aux-recursors', 'elab:match', 'tac:cases', 'tac:rcases', 'tac:obtain', 'tac:induction-with',
               'tac:rw', 'tac:contradiction', 'tac:cases-with', 'elab:fun-pattern-match',
               'elab:literal-nk-patterns', 'elab:equation-def', 'lib:option', 'lib:list'}
    m['M4'] = {f for f in allfeat if f.startswith(('elab:do', 'lib:monad', 'lib:state', 'lib:forin', 'elab:string',
                                                   'lib:string'))} | {'elab:structure-instance-lib'}
    m['M5'] = {'tac:simp', 'tac:simp-only', 'tac:simp-at', 'lib:omega-certificate', 'tac:omega',
               'elab:structural-recursion'}
    m['M6'] = {'elab:equation-lemmas', 'tac:unfold'}
    m['M7'] = {'elab:inductive-decl', 'elab:structure-decl', 'elab:instance-decl', 'elab:deriving-Repr',
               'elab:deriving-DecidableEq', 'lib:inhabited-repr', 'elab:structure-instance', 'elab:dot-ctor'}
    return m


def simulate(needs, milestones):
    """Per milestone: the cumulative set of commands that match, in the base script's closure order."""
    allfeat = set().union(*needs.values())
    parse = {f for f in allfeat if f.startswith('parse:')}
    met, done = set(parse), set()

    def close():
        while True:
            for k in list(done):
                nm = k.split(':', 1)[1]
                if nm != '-':
                    met.add('decl:' + nm)
            new = [k for k in needs if k not in done and needs[k] <= met]
            if not new:
                return
            done.update(new)

    close()
    start = set(done)
    first = {k: "start" for k in done}
    rows = []
    covered = set(parse)
    for m in ORDER:
        met |= milestones[m]
        covered |= milestones[m]
        before = set(done)
        close()
        for k in done - before:
            first[k] = m
        rows.append((m, sorted(done)))
    left = {f for f in allfeat if not f.startswith('decl:')} - covered
    return rows, first, start, sorted(left), sorted(k for k in needs if k not in done)


def ms_rank_of(m):
    return -1 if m == "start" else ORDER.index(m)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--inputs", required=True, help="the pinned inputs (the corpus side's sim/inputs)")
    ap.add_argument("--out", required=True, help="the output directory")
    ap.add_argument("--no-pin-check", action="store_true", help="for the planted-fault runs only")
    a = ap.parse_args()
    os.makedirs(a.out, exist_ok=True)

    # pins
    pins = os.path.join(a.inputs, "MANIFEST.sha256")
    if not a.no_pin_check:
        if not os.path.exists(pins):
            sys.stderr.write("simulate_rev: inputs/MANIFEST.sha256 missing\n")
            return 2
        bad = []
        with open(pins, encoding="utf-8") as fh:
            for line in fh:
                digest, name = line.strip().split("  ", 1)
                p = os.path.join(a.inputs, name)
                if not os.path.exists(p) or sha256(p) != digest:
                    bad.append(name)
        if bad:
            sys.stderr.write("simulate_rev: inputs differ from their pins: " + ", ".join(bad) + "\n")
            return 2

    with open(os.path.join(a.inputs, "analysis.json"), encoding="utf-8") as fh:
        analysis = json.load(fh)
    base_needs = {k: set(v) for k, v in analysis["needs"].items()}
    for k, v in base_needs.items():
        if 'lib:forin-range' in v:
            v.add('elab:structure-instance-lib')
    M_base = base_milestones(base_needs)

    # ---- the base, and its check against the plan's own result
    rows0, first0, start0, left0, incomplete0 = simulate(base_needs, M_base)
    plan = json.load(open(os.path.join(a.inputs, "plan_simulation_result.json"), encoding="utf-8"))
    plan_counts = [(r[0], r[1]) for r in plan["rows"]]
    base_counts = [(m, len(s)) for m, s in rows0]
    base_ok = plan_counts == base_counts

    # ---- the extension
    # kind -> feature
    tkind_inv = {}
    for feat, kinds in analysis["tkind"].items():
        for k in kinds:
            tkind_inv["Lean.Parser.Tactic." + k] = feat
    extra = {r["kind"]: r["feature"] for r in read_tsv(os.path.join(a.inputs, "kind_features_extra.tsv"))}
    new_feat_ms = {r["feature"]: r["milestone"] for r in read_tsv(os.path.join(a.inputs, "new_features.tsv"))}
    census = read_tsv(os.path.join(a.inputs, "macro_census.tsv"))
    expansions = collections.defaultdict(collections.Counter)
    for r in read_tsv(os.path.join(a.inputs, "macro_expansions.tsv")):
        expansions[r["decl"]][r["kind"]] += int(r["count"])

    M = {m: set(s) for m, s in M_base.items()}
    for f, ms in new_feat_ms.items():
        M[ms].add(f)
    added = collections.defaultdict(lambda: collections.defaultdict(set))  # command -> feature -> {macro}
    macro_rows = []
    class_uses = collections.Counter()
    unmapped = collections.Counter()
    for r in census:
        cl, sk, decl = r["class"], r["syntax_kind"], r["decl"]
        # reaching_commands: the commands that expand the macro, committed or in an alternative Lean undid
        # (part 1e, macroCalls); declined_commands: the commands where the macro was tried and declined.  A tried
        # macro is run either way, so its features are needed by every one of these commands.
        reaching = sorted(set(r["reaching_commands"].split()) | set((r.get("declined_commands") or "").split()))
        class_uses[cl] += len(reaching)
        feats = set()
        kinds_txt, unm = [], []
        if cl in ("template", "program"):
            feats.add("macro:engine")
            for kind in sorted(expansions.get(decl, {})):
                if kind == "-":
                    # the expansion has no node of its own: a mixfix/notation whose right-hand side is a
                    # constant, or a program macro whose syntax is built by Lean code (not readable from the tree)
                    kinds_txt.append("(no produced node)")
                    if cl == "program":
                        unm.append("expansion built by code: features not readable from the tree")
                    continue
                f = tkind_inv.get(kind) or extra.get(kind)
                if f is None:
                    unmapped[kind] += 1
                    unm.append(kind)
                    kinds_txt.append(kind + "=UNMAPPED")
                elif f != "-":
                    feats.add(f)
                    kinds_txt.append(kind + "=" + f)
                else:
                    kinds_txt.append(kind + "=-")
            if cl == "program":
                f = "macro-program:" + sk
                ms = r["d6_milestone"]
                if ms:
                    M[ms].add(f)
                    feats.add(f)
                else:
                    unm.append("no D6 milestone")
        macro_rows.append((decl, cl, sk, len(reaching), " ".join(sorted(feats)), "; ".join(kinds_txt), ",".join(unm)))
        for cmd in reaching:
            stem, idx = cmd.split("#")
            keys = [k for k in base_needs if k.startswith(stem + ".lean#" + idx + ":")]
            if len(keys) != 1:
                sys.stderr.write(f"census command {cmd} matches {len(keys)} demand rows\n")
                return 2
            for f in feats:
                added[keys[0]][f].add(sk)
    needs = {k: set(v) | set(added.get(k, {})) for k, v in base_needs.items()}
    # margins: for each (command, added feature) how far the feature's milestone lies before the command's own
    margins = []
    for k in sorted(added):
        for f in sorted(added[k]):
            mf = next((m for m in ORDER if f in M[m]), "none")
            slack = ms_rank_of(first0[k]) - ms_rank_of(mf) if mf != "none" else None
            margins.append((k, f, mf, first0[k], slack, "/".join(sorted(added[k][f]))))
    # the dependency features (decl:...) stay as in the base
    rows1, first1, start1, left1, incomplete1 = simulate(needs, M)

    # ---- changes, command by command
    def ms_rank(m):
        return -1 if m == "start" else ORDER.index(m)

    changes = []
    for k in sorted(base_needs):
        if first0[k] != first1.get(k):
            old, new = first0[k], first1.get(k, "never")
            blockers = []
            for f in sorted(added.get(k, {})):
                mf = next((m for m in ORDER if f in M[m]), "none")
                if mf == "none" or (new != "never" and ms_rank(mf) > ms_rank(old)):
                    blockers.append(f"{f}@{mf} via {'/'.join(sorted(added[k][f]))}")
            changes.append((k, old, new, "; ".join(blockers)))

    def w(name, header, rows):
        with open(os.path.join(a.out, name), "w", encoding="utf-8", newline="\n") as fh:
            fh.write("\t".join(header) + "\n")
            for r in rows:
                fh.write("\t".join(str(c) for c in r) + "\n")

    counts = []
    prev0 = prev1 = 0
    for (m, s0), (_m, s1), (_, c0) in zip(rows0, rows1, plan_counts):
        counts.append((m, c0, len(s0), len(s1), len(s1) - prev1, len(s0) - len(set(s0) & set(s1))))
        prev0, prev1 = len(s0), len(s1)
    w("counts.tsv", ["milestone", "plan", "base_script", "with_macros", "new_in_milestone", "base_commands_lost"],
      counts)
    w("margins.tsv", ["command", "added_feature", "feature_milestone", "base_milestone_of_command", "slack",
                      "via_macro"], margins)
    w("changes.tsv", ["command", "base_milestone", "with_macros_milestone", "blocking_features"], changes)
    w("macro_features.tsv", ["decl", "class", "syntax_kind", "reaching_commands", "features", "kinds",
                             "unmapped"], sorted(macro_rows))
    with open(os.path.join(a.out, "predicted.json"), "w", encoding="utf-8", newline="\n") as fh:
        json.dump({"base_start": sorted(start0), "milestones": {m: s for m, s in rows1},
                   "base_milestones": {m: s for m, s in rows0}}, fh, indent=1, sort_keys=True)
        fh.write("\n")
    summary = {"base_matches_plan": base_ok, "plan_counts": plan_counts, "base_counts": base_counts,
               "with_macro_counts": [(m, len(s)) for m, s in rows1],
               "start": len(start1), "changed_commands": len(changes),
               "macro_class_entries": dict(collections.Counter(r["class"] for r in census)),
               "macro_class_command_uses": dict(class_uses),
               "unmapped_kinds": dict(unmapped), "features_in_no_milestone_base": left0,
               "features_in_no_milestone_with_macros": left1, "incomplete_base": incomplete0,
               "incomplete_with_macros": incomplete1,
               "commands_with_macro_features": len(added),
               "tight_margins": sum(1 for m in margins if m[4] == 0),
               "negative_margins": sum(1 for m in margins if m[4] is not None and m[4] < 0)}
    with open(os.path.join(a.out, "summary.json"), "w", encoding="utf-8", newline="\n") as fh:
        json.dump(summary, fh, indent=1, sort_keys=True)
        fh.write("\n")
    print("start", len(start1), "| base matches plan:", base_ok)
    for (m, c0, b, n, new, lost) in counts:
        print(f"{m:3s} plan {c0:3d} base {b:3d} with macros {n:3d}  (+{new})")
    print("changed commands:", len(changes), "| unmapped kinds:", dict(unmapped))
    print("features not in any milestone:", left1, "| incomplete:", incomplete1)
    return 0 if base_ok and not incomplete1 else 1


if __name__ == "__main__":
    sys.exit(main())
