#!/usr/bin/env python3
"""Gate G-7 of wave E0 (dump-b, parts 1c-1i): one planted fault per gate G-1 to G-6, each run
through the real gate script on a copy of real data (the real data is never changed); every gate
must FAIL on its fault, and G-7 passes when every fault is caught.

Usage: planted_faults_b.py --gate DIR --trees DIR --src DIR --macros DIR --library DIR --out DIR
                           [--librarydump BIN] [--sysroot DIR] [--guard CMD]
  --gate   the corpus's gate directory (g3/, file/async-false/, fixtures-snapshot/, hash/, init-constants.tsv)
  --trees  the corpus's trees directory (for the G-4 verification and the G-6 fault)
  --src    Lean's src/lean (for the G-4 verification, the G-6 fault and the G-5 module source)
  --macros the corpus's macro census directory (macro-sources.tsv of the census)
  --library the private-level library dump (macroAttribute keys, for the G-4 verification)
  --out    where the faulty copies and the report (`planted-faults.txt`) go
  --librarydump the dump tool (default: this package's `.lake/build/bin/librarydump`)
  --sysroot the pinned toolchain (default: $OXILEAN_LEAN_SYSROOT)
  --guard  the memory guard, called as `<guard> 4000 cmd…` (default: $OXILEAN_LEAN_GUARD)

Faults:
  G-3  one original leaf of the positions sidecar of s01_term_fun shifted by one byte;
  G-1  one aux constant (the first `.match_1`) dropped from s01_term_fun.commands.jsonl; and the
       async-true recording of s01_term_fun given to `check_file.py --async false` (refused, GK-10);
  G-2  one hash value (the first `name` row) changed by one;
  G-4  one macro source attributed to the command before its own, and one yardstick expansion
       attributed to the wrong class in commands.tsv;
  G-5  one exported constant of a premise module altered: a copy of `Init/Coe.lean` with the
       implicit binders of `Lean.Internal.coeM` swapped (`{β α : Type u}`), re-elaborated by
       `librarydump premise` with Lean's build options; `check_premise.py` must fail and name
       exactly that constant at both levels (gatekeeper GK-12);
  G-6  one leaf of a tree altered: the first original atom of a command tree of `Init/Coe`'s
       tree file gets its last character changed; `check_positions.py` must fail on it (GK-12).
"""
import argparse
import gzip
import json
import os
import shutil
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))


def run(cmd):
    p = subprocess.run(cmd, capture_output=True, text=True)
    return p.returncode, (p.stdout + p.stderr)


def main():
    ap = argparse.ArgumentParser()
    for a in ("--gate", "--trees", "--src", "--macros", "--library", "--out"):
        ap.add_argument(a, required=True)
    ap.add_argument("--librarydump",
                    default=os.path.join(os.path.dirname(HERE), ".lake", "build", "bin", "librarydump"))
    ap.add_argument("--sysroot", default=os.environ.get("OXILEAN_LEAN_SYSROOT"))
    ap.add_argument("--guard", default=os.environ.get("OXILEAN_LEAN_GUARD"))
    a = ap.parse_args()
    os.makedirs(a.out, exist_ok=True)
    report = []

    # G-3: shift one original leaf
    d = os.path.join(a.out, "g3")
    shutil.rmtree(d, ignore_errors=True)
    shutil.copytree(os.path.join(a.gate, "g3", "fx_s01_term_fun", "v3pos"), d)
    pos_path = os.path.join(d, "s01_term_fun.pos.jsonl")
    with open(pos_path, encoding="utf-8") as fh:
        recs = [json.loads(l) for l in fh]
    shifted = None
    for r in recs[1:]:
        for k, info in enumerate(r["info"]):
            if info and info[0] == "o" and info[6] > info[3]:
                info[3] += 1
                info[6] += 1
                shifted = (r.get("i"), k)
                break
        if shifted:
            break
    with open(pos_path, "w", encoding="utf-8") as fh:
        for r in recs:
            fh.write(json.dumps(r, separators=(",", ":"), ensure_ascii=False) + "\n")
    rc, txt = run([sys.executable, os.path.join(HERE, "check_positions.py"), "--src",
                   os.path.join(a.gate, "fixtures-snapshot"), "--out", d, "s01_term_fun.lean"])
    report.append(("G-3", f"leaf (cmd {shifted[0]}, item {shifted[1]}) shifted by one byte", rc != 0, txt.strip().splitlines()[0] if txt.strip() else ""))

    # G-1: drop one aux constant
    d = os.path.join(a.out, "file")
    shutil.rmtree(d, ignore_errors=True)
    os.makedirs(d)
    for ext in (".commands.jsonl", ".export.ndjson"):
        shutil.copy(os.path.join(a.gate, "file", "async-false", "s01_term_fun" + ext), d)
    cpath = os.path.join(d, "s01_term_fun.commands.jsonl")
    with open(cpath, encoding="utf-8") as fh:
        recs = [json.loads(l) for l in fh]
    dropped = None
    for r in recs:
        if r["rec"] == "command":
            for c in r["constants"]:
                if json.loads(c["text"])[-1] == "match_1":
                    dropped = c["text"]
                    r["constants"].remove(c)
                    break
        if dropped:
            break
    with open(cpath, "w", encoding="utf-8") as fh:
        for r in recs:
            fh.write(json.dumps(r, separators=(",", ":"), ensure_ascii=False) + "\n")
    rc, txt = run([sys.executable, os.path.join(HERE, "check_file.py"), "--fixtures",
                   os.path.join(a.gate, "fixtures-snapshot"), "--out", d, "--async", "false", "s01_term_fun"])
    fails = [l for l in txt.splitlines() if "\tFAIL\t" in l]
    report.append(("G-1", f"aux constant {dropped} dropped", rc != 0, " ; ".join(l.split("\t")[1] for l in fails)))

    # G-1 (mode, gatekeeper GK-10): the async-true recording checked as async false must be refused
    d = os.path.join(a.out, "file-mode")
    shutil.rmtree(d, ignore_errors=True)
    os.makedirs(d)
    for ext in (".commands.jsonl", ".export.ndjson"):
        shutil.copy(os.path.join(a.gate, "file", "async-true", "s01_term_fun" + ext), d)
    rc, txt = run([sys.executable, os.path.join(HERE, "check_file.py"), "--fixtures",
                   os.path.join(a.gate, "fixtures-snapshot"), "--out", d, "--async", "false", "s01_term_fun"])
    refused = [l for l in txt.splitlines() if "\tmode\tFAIL\t" in l]
    report.append(("G-1", "async-true recording checked as async false", rc != 0 and bool(refused),
                   refused[0].split("\t")[-1] if refused else ""))

    # G-2: change one hash value
    d = os.path.join(a.out, "hash")
    os.makedirs(d, exist_ok=True)
    src_v = os.path.join(a.gate, "hash", "vectors.run1.tsv")
    dst_v = os.path.join(d, "vectors.faulty.tsv")
    changed = None
    with open(src_v, encoding="utf-8") as fi, open(dst_v, "w", encoding="utf-8") as fo:
        for line in fi:
            if changed is None and line.startswith("name\t"):
                k, inp, v = line.rstrip("\n").split("\t")
                line = f"{k}\t{inp}\t{(int(v) + 1) % (1 << 64)}\n"
                changed = inp
            fo.write(line)
    rc, txt = run([sys.executable, os.path.join(HERE, "check_hash.py"), "--vectors", dst_v, "--second",
                   os.path.join(a.gate, "hash", "vectors.run2.tsv"), "--init-constants",
                   os.path.join(a.gate, "init-constants.tsv"), "--texts", os.path.join(a.gate, "hash", "texts.jsonl")])
    fails = [l.split("\t")[0] for l in txt.splitlines() if "\tFAIL" in l]
    report.append(("G-2", f"hash of name {changed} changed by one", rc != 0, " ; ".join(fails)))

    # G-4: a macro attributed to the wrong command
    d = os.path.join(a.out, "macros")
    os.makedirs(d, exist_ok=True)
    src_t = os.path.join(a.macros, "macro-sources.tsv")
    dst_t = os.path.join(d, "macro-sources.faulty.tsv")
    moved = None
    with open(src_t, encoding="utf-8") as fi, open(dst_t, "w", encoding="utf-8") as fo:
        head = fi.readline()
        fo.write(head)
        cols = head.rstrip("\n").split("\t")
        ci = cols.index("cmd")
        for line in fi:
            f = line.rstrip("\n").split("\t")
            if moved is None and f[ci] not in ("", "0"):
                f[ci] = str(int(f[ci]) - 1)
                moved = f[cols.index("decl")]
            fo.write("\t".join(f) + "\n")
    rc, txt = run([sys.executable, os.path.join(HERE, "macro_census.py"), "--verify-only", dst_t,
                   "--library", a.library, "--trees", a.trees, "--src", a.src, "--file-out", "-", "--sim", "-",
                   "--sim-needs", "-", "--plan", "-", "--out", d])
    report.append(("G-4", f"macro {moved} attributed to the previous command", rc != 0, txt.strip().splitlines()[0] if txt.strip() else ""))

    # G-4 (yardstick side): one expansion of commands.tsv attributed to another class
    src_c = os.path.join(a.macros, "commands.tsv")
    dst_c = os.path.join(d, "commands.faulty.tsv")
    wrong = None
    with open(src_c, encoding="utf-8") as fi, open(dst_c, "w", encoding="utf-8") as fo:
        for line in fi:
            if wrong is None and "=template:" in line:
                line = line.replace("=template:", "=program:", 1)
                wrong = line.split("\t")[0] + "#" + line.split("\t")[1]
            fo.write(line)
    rc, txt = run([sys.executable, os.path.join(HERE, "macro_census.py"), "--verify-commands", dst_c,
                   "--library", a.library, "--trees", a.trees, "--src", a.src,
                   "--file-out", os.path.join(a.gate, "file", "async-false"), "--sim", "-", "--sim-needs", "-", "--plan", "-",
                   "--out", a.macros])
    report.append(("G-4", f"command {wrong}: a template expansion attributed as program", rc != 0,
                   txt.strip().splitlines()[0] if txt.strip() else ""))

    report.append(fault_g5(a))
    report.append(fault_g6(a))

    lines = [f"{g}\t{'CAUGHT' if caught else 'MISSED'}\t{what}\t{detail}" for g, what, caught, detail in report]
    text = "\n".join(lines) + "\n" + ("G-7: PASS (every planted fault caught)\n" if all(r[2] for r in report) else "G-7: FAIL\n")
    sys.stdout.write(text)
    with open(os.path.join(a.out, "planted-faults.txt"), "w", encoding="utf-8") as fh:
        fh.write(text)
    return 0 if all(r[2] for r in report) else 1


def fault_g5(a):
    """G-5: re-elaborate a copy of Init/Coe.lean with one exported constant altered."""
    target = '["Lean","Internal","coeM"]'
    what = "exported constant Lean.Internal.coeM altered (implicit binders swapped) in a copy of Init/Coe.lean"
    if not (a.sysroot and a.guard and os.path.exists(a.librarydump)):
        return ("G-5", what, False, "not run: --sysroot, --guard and --librarydump are needed")
    d = os.path.join(a.out, "g5")
    shutil.rmtree(d, ignore_errors=True)
    os.makedirs(os.path.join(d, "src", "Init"))
    with open(os.path.join(a.src, "Init", "Coe.lean"), encoding="utf-8") as fh:
        text = fh.read()
    old = "abbrev Lean.Internal.coeM {m : Type u → Type v} {α β : Type u}"
    if text.count(old) != 1:
        return ("G-5", what, False, "the declaration to alter is not in Init/Coe.lean")
    src = os.path.join(d, "src", "Init", "Coe.lean")
    with open(src, "w", encoding="utf-8") as fh:
        fh.write(text.replace(old, "abbrev Lean.Internal.coeM {m : Type u → Type v} {β α : Type u}"))
    env = dict(os.environ)
    env["PATH"] = os.path.join(a.sysroot, "bin") + os.pathsep + env.get("PATH", "")
    env["LEAN_SYSROOT"] = a.sysroot
    env["LEAN_PATH"] = os.path.join(a.sysroot, "lib", "lean")
    # Lean's own Init build options (src/CMakeLists.txt, lakefile.toml.in) with the CLI's async
    # default, as the real G-5 run
    p = subprocess.run([a.guard, "4000", a.librarydump, "premise", "--src", src, "--module", "Init.Coe",
                        "--out", os.path.join(d, "out"), "-D", "Elab.async=true",
                        "-D", "interpreter.prefer_native=false", "-D", "linter.coreInternal=true",
                        "-D", "pp.rawOnError=true"], capture_output=True, text=True, env=env)
    if p.returncode != 0:
        return ("G-5", what, False, f"librarydump premise exited {p.returncode}: {p.stderr.strip()[-300:]}")
    rc, txt = run([sys.executable, os.path.join(HERE, "check_premise.py"), os.path.join(d, "out"), "Init.Coe"])
    # the per-constant rows: "FAIL\tInit.Coe: <level>: <name key> <kind> <status> <fields>"
    named = [l for l in txt.splitlines()
             if l.startswith("FAIL\t") and (": private: [" in l or ": exported: [" in l)]
    only_target = len(named) == 2 and all(target in l for l in named)
    return ("G-5", what, rc == 1 and only_target,
            " ; ".join(l.split(": ", 1)[1] for l in named) or txt.strip().splitlines()[0])


def fault_g6(a):
    """G-6: one leaf of a real tree altered; the positions check over that file must fail."""
    rel = "Init/Coe"
    d = os.path.join(a.out, "g6")
    shutil.rmtree(d, ignore_errors=True)
    os.makedirs(os.path.join(d, "Init"))
    shutil.copy(os.path.join(a.trees, rel + ".pos.jsonl.gz"), os.path.join(d, "Init"))
    with gzip.open(os.path.join(a.trees, rel + ".jsonl.gz"), "rt", encoding="utf-8") as fh:
        recs = [json.loads(l) for l in fh]
    with gzip.open(os.path.join(a.trees, rel + ".pos.jsonl.gz"), "rt", encoding="utf-8") as fh:
        side = [json.loads(l) for l in fh]
    altered = None
    for r, s in zip(recs[1:], side[1:]):
        # the first quoted atom of the tree text whose info entry is original
        tree = r["tree"]
        k = tree.find('"')
        while k >= 0 and altered is None:
            end = tree.find('"', k + 1)
            atom = tree[k + 1:end]
            if atom.isalpha() and len(atom) > 1:
                new = atom[:-1] + ("x" if atom[-1] != "x" else "y")
                r["tree"] = tree[:k + 1] + new + tree[end:]
                altered = (r.get("i"), atom, new)
            k = tree.find('"', end + 1)
        if altered:
            break
    with open(os.path.join(d, rel + ".jsonl"), "w", encoding="utf-8") as fh:
        for r in recs:
            fh.write(json.dumps(r, separators=(",", ":"), ensure_ascii=False) + "\n")
    what = f"tree leaf {altered[1]!r} of {rel} cmd {altered[0]} changed to {altered[2]!r}" if altered else "no leaf found"
    rc, txt = run([sys.executable, os.path.join(HERE, "check_positions.py"), "--src", a.src, "--out", d,
                   rel + ".lean"])
    mism = [l for l in txt.splitlines() if l.startswith("leaf_mismatch\t")]
    caught = altered is not None and rc == 1 and mism and mism[0] != "leaf_mismatch\t0"
    return ("G-6", what, bool(caught), (txt.strip().splitlines()[0] + " ; " + (mism[0] if mism else "")) if txt.strip() else "")


if __name__ == "__main__":
    sys.exit(main())
