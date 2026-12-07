#!/usr/bin/env python3
"""G-1 (wave E0): check `librarydump file` outputs against the infoview oracle's records.

Usage: check_file.py --fixtures DIR --out DIR --async true|false [--report FILE] STEM...

For every STEM it reads FIXTURES/STEM.steps.jsonl (the recorder's records) and OUT/STEM.commands.jsonl
and OUT/STEM.export.ndjson (the `file` mode) and checks:

  mode       the recording was made in the requested mode (`--async`, the summary's `elabAsync`;
             gatekeeper GK-10: gate G-Y compares the async-false recording, gate G-S the async-true
             one), and the macro calls are recorded exactly in the async-false mode (`macroCalls` of
             every command and the summary's `macroCallsRecorded`); a file of the other mode is
             refused, not compared;

  commands   the number of command records equals the number of distinct `cmd` indices of the
             steps' `decl`/`cmd` records, and every command record has mainModule == the stem;
  elab_names every `elab_names` entry of a `decl` record is a constant the same command added,
             except the `elab_names` of an `example` (Lean elaborates it as `_example`,
             `Lean/Elab/DefView.lean:204`, inside `withoutModifyingEnv`,
             `Lean/Elab/MutualDef.lean:1196`, so it adds no constant): those are counted apart;
  total      the sum of the per-command constants equals `moduleDataConstants` (the constants
             `mkModuleData` writes) and the two name sets are equal;
  export     the export is well formed (every pool reference points to an earlier record, the
             first record is `meta`) and the constants it declares are exactly the added constants
             that are not excluded;
  messages   the messages (severity, start byte, text) equal the steps' `msg` records as multisets.

Prints one line per check and file, then totals; exit 0 when every check passes.
"""
import argparse
import collections
import json
import os
import sys


def name_text(key):
    """`nameKey` text (a JSON array of components) to dotted text, for reports."""
    try:
        comps = json.loads(key)
    except (ValueError, TypeError):
        return str(key)
    return ".".join(str(c) for c in comps)


def load_jsonl(path):
    with open(path, encoding="utf-8") as fh:
        return [json.loads(line) for line in fh if line.strip()]


def export_names(path, problems):
    """Names declared by the export, and well-formedness problems."""
    names = {}       # pool index -> dotted text
    n_expr = 0
    n_level = 1      # level 0 is implicit
    declared = []
    recs = load_jsonl(path)
    if not recs or "meta" not in recs[0]:
        problems.append("export: first record is not meta")
    names[0] = ""

    def name_of(i):
        if i not in names:
            problems.append(f"export: name {i} used before it is defined")
            return f"?{i}"
        return names[i]

    def check_expr(i):
        if not isinstance(i, int) or i >= n_expr:
            problems.append(f"export: expression {i} used before it is defined")

    for r in recs[1:]:
        if "in" in r:
            if r["in"] != len(names):
                problems.append(f"export: name index {r['in']} out of order")
            if "str" in r:
                pre = name_of(r["str"]["pre"])
                names[r["in"]] = (pre + "." if pre else "") + r["str"]["str"]
            else:
                pre = name_of(r["num"]["pre"])
                names[r["in"]] = (pre + "." if pre else "") + str(r["num"]["i"])
        elif "ie" in r:
            if r["ie"] != n_expr:
                problems.append(f"export: expression index {r['ie']} out of order")
            for k, v in r.items():
                if k == "ie" or not isinstance(v, dict):
                    continue
                for kk in ("fn", "arg", "type", "body", "value", "struct", "expr"):
                    if kk in v:
                        check_expr(v[kk])
            n_expr += 1
        elif "il" in r:
            if r["il"] != n_level:
                problems.append(f"export: level index {r['il']} out of order")
            n_level += 1
        else:
            for kind in ("axiom", "def", "opaque", "thm", "quot"):
                if kind in r:
                    declared.append(name_of(r[kind]["name"]))
                    for kk in ("type", "value"):
                        if kk in r[kind]:
                            check_expr(r[kind][kk])
            if "inductive" in r:
                for part in ("types", "ctors", "recs"):
                    for d in r["inductive"][part]:
                        declared.append(name_of(d["name"]))
                        check_expr(d["type"])
    return declared


def check(stem, fixtures, out, want_async):
    res = {}
    steps = load_jsonl(os.path.join(fixtures, stem + ".steps.jsonl"))
    cmds_path = os.path.join(out, stem + ".commands.jsonl")
    if not os.path.exists(cmds_path):
        return {"missing": ["no output"]}
    recs = load_jsonl(cmds_path)
    cmds = [r for r in recs if r["rec"] == "command"]
    summ = [r for r in recs if r["rec"] == "summary"]
    summ = summ[0] if summ else {}
    # mode: refuse a recording of the other mode before anything is compared
    p = []
    if summ.get("elabAsync") is not want_async:
        p.append(f"recorded with elabAsync={summ.get('elabAsync')}, requested {want_async}: refused")
        return {"mode": p}
    if summ.get("macroCallsRecorded") is not (not want_async):
        p.append(f"macroCallsRecorded={summ.get('macroCallsRecorded')} in the async={want_async} mode")
    for c in cmds:
        if (c.get("macroCalls") is None) != want_async:
            p.append(f"cmd {c['cmd']}: macroCalls {'present' if want_async else 'missing'}")
    if not want_async and summ.get("macroCallsUnattributed") != 0:
        p.append(f"{summ.get('macroCallsUnattributed')} macro calls without a command")
    res["mode"] = p
    # commands
    p = []
    want = {r["cmd"] for r in steps if r["rec"] in ("decl", "cmd")}
    if len(cmds) != len(want):
        p.append(f"{len(cmds)} command records, steps have {len(want)} commands")
    for c in cmds:
        if name_text(c.get("mainModule")) != stem:
            p.append(f"cmd {c['cmd']}: mainModule {c.get('mainModule')}")
    res["commands"] = p
    # elab_names
    p = []
    added = {c["cmd"]: {name_text(k["text"]) for k in c["constants"]} for c in cmds}
    n_elab = 0
    n_example = [0]
    for r in steps:
        if r["rec"] != "decl":
            continue
        for n in r["elab_names"]:
            n_elab += 1
            if r.get("kind") == "example":
                n_example[0] += 1
                if n in added.get(r["cmd"], set()):
                    p.append(f"cmd {r['cmd']}: example name {n} was added as a constant")
                continue
            if n not in added.get(r["cmd"], set()):
                p.append(f"cmd {r['cmd']}: elab_name {n} not among {sorted(added.get(r['cmd'], set()))}")
    res["elab_names"] = p
    # total
    p = []
    all_added = [name_text(k["text"]) for c in cmds for k in c["constants"]]
    if len(all_added) != summ.get("moduleDataConstants"):
        p.append(f"per-command sum {len(all_added)} != moduleDataConstants {summ.get('moduleDataConstants')}")
    md = {name_text(k) for k in summ.get("moduleDataConstantNames", [])}
    if set(all_added) != md:
        p.append(f"name sets differ: only per-command {sorted(set(all_added) - md)}, only moduleData {sorted(md - set(all_added))}")
    res["total"] = p
    # export
    p = []
    declared = export_names(os.path.join(out, stem + ".export.ndjson"), p)
    want_decl = sorted(name_text(k["text"]) for c in cmds for k in c["constants"] if k.get("excluded") is None)
    if sorted(declared) != want_decl:
        p.append(f"export declares {len(declared)} constants, expected {len(want_decl)}: "
                 f"only export {sorted(set(declared) - set(want_decl))}, missing {sorted(set(want_decl) - set(declared))}")
    res["export"] = p
    # messages
    p = []
    mine = collections.Counter()
    for c in cmds:
        for m in c["messages"]:
            mine[(m["severity"], m["pos"]["byte"], m["text"])] += 1
    theirs = collections.Counter()
    for r in steps:
        if r["rec"] == "msg":
            theirs[(r["severity"], r["range"]["byte"][0], r["text"])] += 1
    if mine != theirs:
        p.append(f"messages differ: only file {list((mine - theirs).elements())}, only steps {list((theirs - mine).elements())}")
    res["messages"] = p
    res["_counts"] = {"commands": len(cmds), "constants": len(all_added), "elab_names": n_elab,
                      "messages": sum(theirs.values()), "export_decls": len(declared),
                      "example_names": n_example[0]}
    return res


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--fixtures", required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--async", dest="mode", required=True, choices=["true", "false"])
    ap.add_argument("--report")
    ap.add_argument("stems", nargs="+")
    a = ap.parse_args()
    lines = []
    ok = True
    tot = collections.Counter()
    for stem in a.stems:
        res = check(stem, a.fixtures, a.out, a.mode == "true")
        for k, v in res.items():
            if k == "_counts":
                tot.update(v)
                continue
            lines.append(f"{stem}\t{k}\t{'PASS' if not v else 'FAIL'}\t{' | '.join(v)}")
            if v:
                ok = False
    lines.append("totals\t" + "\t".join(f"{k}={v}" for k, v in sorted(tot.items())))
    lines.append(f"G-1 (async {a.mode}): " + ("PASS" if ok else "FAIL"))
    text = "\n".join(lines) + "\n"
    sys.stdout.write(text)
    if a.report:
        with open(a.report, "w", encoding="utf-8") as fh:
            fh.write(text)
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
