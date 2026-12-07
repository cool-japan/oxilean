#!/usr/bin/env python3
"""Planted faults for the lists, the split and the reader (gates G-1..G-3 of step 4).  Each fault is a damaged
copy of an input or a script; the named gate must turn red.

Usage: planted_faults_gs.py --library DIR --trees DIR --lean-lib DIR --src-lean DIR --macros-tsv FILE
                            --route2 DIR --lists DIR --work DIR      (nothing is written outside --work)
  --library     the Init dump (part 1b)          --trees     the G-S trees (part 1h)
  --lean-lib    the toolchain's lib/lean         --src-lean  Lean's source root (src/lean)
  --macros-tsv  part 1e's macro-sources.tsv      --route2    the hash gate's route-2 name lists (std-dir.txt,
                                                             init-dir.txt)
  --lists       the pinned lists: gs/ and the reader's files in work/ (run_gs.sh writes both; only read)"""
import argparse
import os
import shutil
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ap = argparse.ArgumentParser()
for _k in ("--library", "--trees", "--lean-lib", "--src-lean", "--macros-tsv", "--route2", "--lists", "--work"):
    ap.add_argument(_k, required=True)
a = ap.parse_args()
LIB = a.lean_lib
SRC = a.src_lean
PY = [sys.executable, "-I"]
shutil.rmtree(a.work, ignore_errors=True)
os.makedirs(a.work)
GOOD = os.path.join(a.lists, "work")


def sh(cmd, env=None):
    p = subprocess.run(cmd, capture_output=True, text=True, env=env)
    return p.returncode, p.stdout + p.stderr


results = []


def record(name, gate, caught, detail):
    results.append((name, gate, caught, detail))


def build(out, d15=None, entries=None):
    os.makedirs(out, exist_ok=True)
    cmd = PY + [os.path.join(HERE, "build_gs_lists.py"), "--library", a.library, "--trees",
                a.trees, "--src-lean", SRC, "--lean-lib", LIB, "--std-consts",
                os.path.join(GOOD, "std-consts.tsv"), "--attr-entries",
                entries or os.path.join(GOOD, "attr-entries.tsv"), "--d15", d15 or os.path.join(HERE, "d15_oos.tsv"),
                "--out", out]
    return sh(cmd)


def check(gs):
    return sh(PY + [os.path.join(HERE, "check_gs.py"), "--gs", gs, "--macros-tsv", a.macros_tsv])


def read(p):
    with open(p, encoding="utf-8") as fh:
        return fh.read()


def write(p, t):
    with open(p, "w", encoding="utf-8", newline="\n") as fh:
        fh.write(t)


# F1: the reader takes the unsafe flag of definitions from nowhere -> check_olean_reader (Init rows against the dump)
src = read(os.path.join(HERE, "olean_reader.py"))
bad = src.replace("UNSAFE_AT = {0: 0, 1: 0,", "UNSAFE_AT = {0: 0, 1: None,")
assert bad != src
p = os.path.join(a.work, "olean_reader_f1.py")
write(p, bad)
out = os.path.join(a.work, "f1.tsv")
sh(PY + [p, "--lib-dir", LIB, "--root", "Init", "--root", "Std", "--out", out])
rc, txt = sh(PY + [os.path.join(HERE, "check_olean_reader.py"), "--library", a.library,
                   "--reader-out", out, "--std-names", os.path.join(a.route2, "std-dir.txt"),
                   "--init-names", os.path.join(a.route2, "init-dir.txt")])
record("reader reads the unsafe flag of definitions from the wrong place", "check_olean_reader", rc != 0,
       txt.strip().splitlines()[0] if txt.strip() else "")

# F2: the externAttr entries of one module dropped -> check_gs (entries against the census, 695)
ent = read(os.path.join(GOOD, "attr-entries.tsv")).split("\n")
dropped = [ln for ln in ent if ln.split("\t")[:2] != ["Init.Data.Nat.Gcd", "Lean.externAttr"]]
p = os.path.join(a.work, "attr-f2.tsv")
write(p, "\n".join(dropped))
out = os.path.join(a.work, "gs-f2")
build(out, entries=p)
rc, txt = check(out)
record("extern entries of Init.Data.Nat.Gcd dropped", "check_gs (entries against the census)", rc != 0,
       [ln.strip() for ln in txt.splitlines() if "FAIL" in ln][:1])

# F3: the D15 grind module row removed -> counts move and the kind/token cross-check disagrees
d15 = read(os.path.join(HERE, "d15_oos.tsv")).split("\n")
p = os.path.join(a.work, "d15-f3.tsv")
write(p, "\n".join(ln for ln in d15 if "Init.Grind.Tactics" not in ln))
out = os.path.join(a.work, "gs-f3")
build(out)
build(out, d15=p)
good_ex = read(os.path.join(a.lists, "gs", "exclusions.tsv"))
bad_ex = read(os.path.join(out, "exclusions.tsv"))


def disagreements(path):
    return [ln.strip() for ln in open(path, encoding="utf-8")
            if "oos-kind-token-disagree" in ln and "command:" in ln and ln.startswith("init")]


g, b = disagreements(os.path.join(a.lists, "gs", "notes.tsv")), disagreements(os.path.join(out, "notes.tsv"))
record("D15 grind syntax module dropped from the table", "kind/token cross-check (notes.tsv) and exclusions.tsv",
       g != b and not g, f"init disagreements {g} -> {b} (counts alone do not move: the tokens still find the commands)")

# F4: one declaration row removed from the list -> G-1 (byte comparison with the reproduction)
dl = read(os.path.join(a.lists, "gs", "declarations.tsv")).split("\n")
p = os.path.join(a.work, "declarations-f4.tsv")
write(p, "\n".join(dl[:1000] + dl[1001:]))
rc, txt = sh(["cmp", p, os.path.join(a.lists, "gs", "declarations.tsv")])
record("one declaration row removed", "G-1 cmp against the reproduction", rc != 0, txt.strip())

# F5: the split ignores the salt -> G-3 (two salts must give different lists)
src = read(os.path.join(HERE, "split_corpus.py"))
bad = src.replace('salt = raw.encode("utf-8")', 'salt = b"fixed"')
assert bad != src
p = os.path.join(a.work, "split_f5.py")
write(p, bad)
outs = []
for i, s in enumerate(["salt-one", "salt-two"]):
    env = dict(os.environ, OXILEAN_SEAL_SALT=s)
    d = os.path.join(a.work, "split-f5-%d" % i)
    sh(PY + [p, "--modules", os.path.join(a.lists, "gs", "modules.tsv"), "--declarations",
             os.path.join(a.lists, "gs", "declarations.tsv"), "--out-dev", d + "/dev", "--out-sealed", d + "/sealed"], env)
    outs.append(read(os.path.join(d, "dev", "dev-modules.tsv")))
record("split ignores the salt", "G-3 salt dependence", outs[0] == outs[1], "same lists under two salts")

# F6: the split accepts an empty salt -> G-3 (refusal)
bad = src.replace('if raw is None or raw == "":', "if raw is None:")
assert bad != src
p = os.path.join(a.work, "split_f6.py")
write(p, bad)
env = dict(os.environ, OXILEAN_SEAL_SALT="")
d = os.path.join(a.work, "split-f6")
rc, txt = sh(PY + [p, "--modules", os.path.join(a.lists, "gs", "modules.tsv"), "--declarations",
                   os.path.join(a.lists, "gs", "declarations.tsv"), "--out-dev", d + "/dev", "--out-sealed", d + "/sealed"],
             env)
record("split accepts an empty salt", "G-3 refusal", rc == 0, "exit %d (the good script exits 3)" % rc)

# F8: the D15 grind attribute module row removed -> the grind-attribute count by kind-name prefix disagrees
d15 = read(os.path.join(HERE, "d15_oos.tsv")).split("\n")
p = os.path.join(a.work, "d15-f8.tsv")
write(p, "\n".join(ln for ln in d15 if "Init.Grind.Attr" not in ln))
out = os.path.join(a.work, "gs-f8")
build(out, d15=p)
rc, txt = sh(PY + [os.path.join(HERE, "check_grind_attribute.py"), "--trees", a.trees, "--gs", out,
                   "--src-lean", SRC])
record("D15 grind attribute module dropped from the table", "check_grind_attribute", rc != 0,
       txt.strip().splitlines()[0] if txt.strip() else "")

# F7: the .ilean positions of one module shifted by one line -> check_attribution (second route for Std positions)
import json as _json
for tag, shift in (("control", 0), ("shifted", 1)):
    d = os.path.join(a.work, "lean-lib-" + tag, "Init")
    os.makedirs(d, exist_ok=True)
    il = _json.load(open(os.path.join(LIB, "Init", "Core.ilean"), encoding="utf-8"))
    refs = il["references"]
    for i in range(1, len(refs), 2):
        if refs[i].get("definition"):
            refs[i]["definition"][0] += shift
            refs[i]["definition"][2] += shift
    _json.dump(il, open(os.path.join(d, "Core.ilean"), "w", encoding="utf-8"))
    rc, txt = sh(PY + [os.path.join(HERE, "check_attribution.py"), "--library", a.library,
                       "--lean-lib", os.path.join(a.work, "lean-lib-" + tag), "--src-lean", SRC])
    if tag == "control":
        control_ok = rc == 0 and "agree" in txt
        control_txt = txt.strip().splitlines()[0]
    else:
        record("ilean definitions of Init.Core shifted by one line", "check_attribution", control_ok and rc != 0,
               "control: " + control_txt + " | shifted: " + txt.strip().splitlines()[0])

# F9: the grind-attribute status column lost (every row 0) -> check_gs (measurable without the grind attribute,
# 109,445, and the module-level reading's counts move)
gs9 = os.path.join(a.work, "gs-f9")
shutil.copytree(os.path.join(a.lists, "gs"), gs9)
dl = read(os.path.join(gs9, "declarations.tsv")).split("\n")
gi = dl[0].split("\t").index("grind_attribute")
for i in range(1, len(dl)):
    if dl[i]:
        f = dl[i].split("\t")
        f[gi] = "0"
        dl[i] = "\t".join(f)
write(os.path.join(gs9, "declarations.tsv"), "\n".join(dl))
rc, txt = check(gs9)
record("grind_attribute status column zeroed", "check_gs (count without the grind attribute)", rc != 0,
       [ln.strip() for ln in txt.splitlines() if "FAIL" in ln][:1])

# F10: the builder counts the grind attribute as a reason again (the status is not split off) -> check_gs (the
# status identity and the measurable count 117,040)
src = read(os.path.join(HERE, "build_gs_lists.py"))
bad = src.replace("            reasons.discard(GRIND_STATUS)\n", "")
bad = bad.replace('"exec-lean-code", "oos-tactic"]', '"exec-lean-code", "oos-tactic", "grind-attribute"]', 1)
assert bad != src
shutil.copyfile(os.path.join(HERE, "gs_common.py"), os.path.join(a.work, "gs_common.py"))
p = os.path.join(a.work, "build_gs_lists_f10.py")
write(p, bad)
out = os.path.join(a.work, "gs-f10")
os.makedirs(out, exist_ok=True)
sh(PY + [p, "--library", a.library, "--trees", a.trees, "--src-lean", SRC, "--lean-lib", LIB, "--std-consts",
         os.path.join(GOOD, "std-consts.tsv"), "--attr-entries", os.path.join(GOOD, "attr-entries.tsv"), "--d15",
         os.path.join(HERE, "d15_oos.tsv"), "--out", out])
rc, txt = check(out)
record("builder treats the grind attribute as a reason", "check_gs (status identity, 117,040)", rc != 0,
       [ln.strip() for ln in txt.splitlines() if "FAIL" in ln][:1])

ok = True
with open(os.path.join(a.work, "planted-faults-gs.txt"), "w", encoding="utf-8") as fh:
    for name, gate, caught, detail in results:
        line = "%s\t%s\t[%s]\t%s" % ("CAUGHT" if caught else "MISSED", name, gate, detail)
        print(line)
        fh.write(line + "\n")
        ok = ok and caught
sys.exit(0 if ok else 1)
