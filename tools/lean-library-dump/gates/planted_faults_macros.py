#!/usr/bin/env python3
"""Planted faults of the macro census gates (gatekeeper GK-7). Each fault is made in a copy below
--work and must turn its gate red; the unchanged inputs must pass first.

Usage: planted_faults_macros.py --macros DIR --file-out DIR --traces DIR --src DIR --check-gs FILE
                                --gs DIR --work DIR --token-command MODULE:CMD

  --macros        the census (macro_census.py --out: macro-sources.tsv, census.tsv, commands.tsv)
  --file-out      the async-false `librarydump file` recordings the census was made from
  --traces        run_macro_trace.sh's output
  --src           the directory of the yardstick files (macro_trace_check.py --src)
  --check-gs      tools/elab-core-gates/corpus/check_gs.py (exact macro comparison with its gs/ lists)
  --gs            check_gs.py's --gs directory
  --work          an empty or reusable directory for the copies
  --token-command the defining command (MODULE:CMD, command index of macro-sources.tsv) of a macro
                  whose right-hand side is a quotation that splices a token antiquotation (`%$tk`),
                  e.g. Init.Conv:41 (`all_goals%$tk`, Init/Conv.lean:233): the fault's target, an
                  input of the test, not a rule of the census

Faults:
  F1  token-antiquotation macro classified `program`: that command's rows in macro-sources.tsv get
      class `program` -> check_gs.py must FAIL (its own implementation says template).
  F2  a dropped failed-alternative row: the first command with an expansion Lean undid that the
      trace shows and no other column of the command does loses its `uncommitted` column -> macro_census.verify_commands must report it, and
      macro_trace_check.py must FAIL (the trace still shows that kind).
Exit 0 when every fault is detected and the clean inputs pass; 1 otherwise; 2 on usage errors.
"""
import argparse
import csv
import json
import os
import shutil
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
from macro_census import verify_commands  # noqa: E402


def run(cmd):
    p = subprocess.run(cmd, capture_output=True, text=True)
    return p.returncode, (p.stdout + p.stderr).strip().splitlines()[-1:] if (p.stdout or p.stderr) else []


def read_tsv(path):
    with open(path, encoding="utf-8") as fh:
        rows = list(csv.reader(fh, delimiter="\t", quoting=csv.QUOTE_NONE))
    return rows[0], rows[1:]


def write_tsv(path, head, rows):
    with open(path, "w", encoding="utf-8") as fh:
        fh.write("\n".join("\t".join(r) for r in [head] + rows) + "\n")


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    for k in ("--macros", "--file-out", "--traces", "--src", "--check-gs", "--gs", "--work"):
        ap.add_argument(k, required=True)
    ap.add_argument("--token-command", required=True)
    a = ap.parse_args()
    os.makedirs(a.work, exist_ok=True)
    results = []
    gs_cmd = [sys.executable, "-I", a.check_gs, "--gs", a.gs, "--macros-tsv"]
    trace_cmd = [sys.executable, "-I", os.path.join(HERE, "macro_trace_check.py"), "--traces", a.traces,
                 "--file-out", a.file_out, "--src", a.src, "--commands-tsv"]
    src = os.path.join(a.macros, "macro-sources.tsv")
    cmds = os.path.join(a.macros, "commands.tsv")
    census = os.path.join(a.macros, "census.tsv")

    rc, tail = run(gs_cmd + [src])
    results.append(("clean check_gs", rc == 0, tail))
    clean_report = os.path.join(a.work, "clean.trace-report.txt")
    rc, tail = run(trace_cmd + [cmds, "--report", clean_report])
    results.append(("clean macro_trace_check", rc == 0, tail))
    traced = set()
    with open(clean_report, encoding="utf-8") as fh:
        for line in fh:
            f = line.rstrip("\n").split("\t")
            if len(f) >= 3 and f[2].startswith("trace ") and int(f[2].split()[1]) > 0:
                traced.add((f[0], f[1]))
    probs = verify_commands(cmds, census, a.file_out)
    results.append(("clean verify_commands", not probs, probs[:2]))

    # F1
    head, rows = read_tsv(src)
    ix = {h: i for i, h in enumerate(head)}
    m, c = a.token_command.rsplit(":", 1)
    target = (json.dumps(m.split("."), separators=(",", ":")), c)
    hit = 0
    for r in rows:
        if target and (r[ix["decl_module"]], r[ix["cmd"]]) == target:
            r[ix["class"]] = "program"
            hit += 1
    f1 = os.path.join(a.work, "F1.macro-sources.tsv")
    write_tsv(f1, head, rows)
    rc, tail = run(gs_cmd + [f1])
    results.append((f"F1 {target} ({hit} rows) -> program: check_gs red", hit > 0 and rc != 0, tail))

    # F2
    head, rows = read_tsv(cmds)
    ix = {h: i for i, h in enumerate(head)}
    dropped = None
    def kinds(text):
        out = set()
        for it in text.split(" | "):
            if it:
                k = it.split("=", 1)[0]
                out.add(k[len("Lean.Parser."):] if k.startswith("Lean.Parser.") else k)
        return out
    for r in rows:
        # a command where an undone expansion that the trace shows is the only record of its kind
        # (the info tree and the declined calls do not show it): only the uncommitted column carries it
        user = f"{r[ix['file']]}#{r[ix['cmd']]}"
        only = kinds(r[ix["uncommitted"]]) - kinds(r[ix["attributed"]]) - kinds(r[ix["declined"]])
        if any((user, k) in traced for k in only):
            dropped = f"{r[ix['file']]}#{r[ix['cmd']]}"
            r[ix["uncommitted"]] = ""
            r[ix["uncommitted_expansions"]] = "0"
            break
    d2 = os.path.join(a.work, "F2")
    os.makedirs(d2, exist_ok=True)
    f2 = os.path.join(d2, "commands.tsv")
    write_tsv(f2, head, rows)
    shutil.copyfile(census, os.path.join(d2, "census.tsv"))
    probs = verify_commands(f2, os.path.join(d2, "census.tsv"), a.file_out)
    results.append((f"F2 {dropped} uncommitted dropped: verify_commands red", bool(probs), probs[:1]))
    rc, tail = run(trace_cmd + [f2])
    results.append((f"F2 {dropped} uncommitted dropped: macro_trace_check red", rc != 0, tail))

    ok = True
    for name, good, tail in results:
        ok &= good
        print(f"{'PASS' if good else 'FAIL'}\t{name}\t{' '.join(map(str, tail))[:200]}")
    print("PLANTED-FAULTS-MACROS: " + ("PASS" if ok else "FAIL"))
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
