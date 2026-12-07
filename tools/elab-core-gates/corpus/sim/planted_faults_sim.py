#!/usr/bin/env python3
"""Planted faults for the simulation (gate G-4 of step 4d): each fault must turn the run red or move the counts.
Usage: planted_faults_sim.py --inputs DIR --work DIR   (DIR is created; nothing outside it is written)
  --inputs  the simulation's pinned inputs (the corpus side's sim/inputs; only read)"""
import argparse, json, os, shutil, subprocess, sys

HERE = os.path.dirname(os.path.abspath(__file__))
ap = argparse.ArgumentParser()
ap.add_argument("--inputs", required=True)
ap.add_argument("--work", required=True)
a = ap.parse_args()
os.makedirs(a.work, exist_ok=True)


def run(inputs, out, pin=True):
    cmd = [sys.executable, "-I", os.path.join(HERE, "simulate_rev.py"), "--inputs", inputs, "--out", out]
    if not pin:
        cmd.append("--no-pin-check")
    p = subprocess.run(cmd, capture_output=True, text=True)
    try:
        s = json.load(open(os.path.join(out, "summary.json")))
        counts = [c for _, c in s["with_macro_counts"]]
    except Exception:
        counts = None
    return p.returncode, counts, p.stderr.strip()


def fresh(name):
    d = os.path.join(a.work, name)
    shutil.rmtree(d, ignore_errors=True)
    shutil.copytree(a.inputs, d)
    return d


rc0, base_counts, _ = run(a.inputs, os.path.join(a.work, "out-ref"))
results = []

# 1. a mapping that sends the `binop` kind to a feature that exists only in M7
d = fresh("f1")
p = os.path.join(d, "kind_features_extra.tsv")
t = open(p, encoding="utf-8").read().replace("Lean.Parser.Term.binop\telab:binop", "Lean.Parser.Term.binop\telab:dot-ctor")
open(p, "w", encoding="utf-8").write(t)
rc, counts, err = run(d, os.path.join(a.work, "out-f1"), pin=False)
results.append(("binop mapped to an M7 feature", counts != base_counts, f"counts {counts} vs {base_counts}"))

# 2. the D6 milestone of `if` moved from M4 to M7 (a program macro landing late)
d = fresh("f2")
p = os.path.join(d, "macro_census.tsv")
rows = open(p, encoding="utf-8").read().split("\n")
hdr = rows[0].split("\t")
i_k, i_d = hdr.index("syntax_kind"), hdr.index("d6_milestone")
out = []
for r in rows:
    c = r.split("\t")
    if len(c) > i_d and c[i_k] == "termIfThenElse":
        c[i_d] = "M7"
    out.append("\t".join(c))
open(p, "w", encoding="utf-8").write("\n".join(out))
rc, counts, err = run(d, os.path.join(a.work, "out-f2"), pin=False)
results.append(("`if` program macro at M7", counts != base_counts, f"counts {counts}"))

# 3. an input edited without re-pinning
d = fresh("f3")
open(os.path.join(d, "new_features.tsv"), "a", encoding="utf-8").write("x\tM2\ty\n")
rc, counts, err = run(d, os.path.join(a.work, "out-f3"))
results.append(("input differs from its pin", rc == 2, f"exit {rc}: {err}"))

# 4. the plan's own numbers changed: the base self-check must fail
d = fresh("f4")
p = os.path.join(d, "plan_simulation_result.json")
j = json.load(open(p))
j["rows"][0][1] = 49
json.dump(j, open(p, "w"))
rc, counts, err = run(d, os.path.join(a.work, "out-f4"), pin=False)
results.append(("plan numbers differ from the base run", rc == 1, f"exit {rc}"))

# 5. a macro dropped from the census: the changes must not be silent (command uses of macros shrink)
d = fresh("f5")
p = os.path.join(d, "macro_census.tsv")
rows = open(p, encoding="utf-8").read().split("\n")
hdr = rows[0].split("\t")
i_k, i_r = hdr.index("syntax_kind"), hdr.index("reaching_commands")
keep = [r for r in rows if r.split("\t")[i_k:i_k + 1] != ["term_+_"]]
open(p, "w", encoding="utf-8").write("\n".join(keep))
rc, _, _ = run(d, os.path.join(a.work, "out-f5"), pin=False)
s5 = json.load(open(os.path.join(a.work, "out-f5", "summary.json")))
s0 = json.load(open(os.path.join(a.work, "out-ref", "summary.json")))
results.append(("`+` dropped from the census", s5["macro_class_command_uses"] != s0["macro_class_command_uses"],
                f"template uses {s5['macro_class_command_uses']['template']} vs {s0['macro_class_command_uses']['template']}"))

ok = True
with open(os.path.join(a.work, "planted-faults-sim.txt"), "w", encoding="utf-8") as fh:
    for name, caught, detail in results:
        line = f"{'CAUGHT' if caught else 'MISSED'}\t{name}\t{detail}"
        print(line)
        fh.write(line + "\n")
        ok = ok and caught
sys.exit(0 if ok else 1)
