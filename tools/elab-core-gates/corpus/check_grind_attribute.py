#!/usr/bin/env python3
"""Second route for the `grind-attribute` reason (gate G-2): count, per corpus, the commands that carry a grind
attribute or are a grind command by the NAME of the node kinds in the trees (a kind below Lean.Parser.Attr.grind,
Lean.Parser.Attr.lia, Lean.Parser.Command.grind*, Lean.Parser.Command.initGrind*, outside quotations), and compare
with the builder's count (notes.tsv `command:grind-attribute`), which derives the kinds from the constants of the
D15 grind modules instead.

Usage: check_grind_attribute.py --trees DIR --gs DIR   (exit 1 on a difference)"""
import argparse
import csv
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from gs_common import read_tree  # noqa: E402
from build_gs_lists import kinds_outside_quotations, source_modules  # noqa: E402

PREFIXES = ("Lean.Parser.Attr.grind", "Lean.Parser.Attr.lia", "Lean.Parser.Command.grind",
            "Lean.Parser.Command.initGrind")

ap = argparse.ArgumentParser()
ap.add_argument("--trees", required=True)
ap.add_argument("--gs", required=True)
ap.add_argument("--src-lean", required=True)
a = ap.parse_args()
got = {"init": 0, "std": 0}
for parts, src, umb in source_modules(a.src_lean):
    tr = read_tree(a.trees, parts)
    if not tr:
        continue
    for c in tr[1]:
        t = c["tree"]
        if not any(p in t for p in PREFIXES):
            continue
        if any(k.startswith(PREFIXES) for k in kinds_outside_quotations(t)):
            got[src] += 1
want = {}
with open(os.path.join(a.gs, "notes.tsv"), encoding="utf-8") as fh:
    for r in csv.DictReader(fh, delimiter="\t"):
        if r["note"] == "command:grind-attribute":
            want[r["corpus"]] = int(r["count"])
ok = got == want
print(f"commands with a grind attribute or grind command: by kind-name prefix {got}, by D15-module derivation {want}")
print("RESULT", "PASS" if ok else "FAIL")
sys.exit(0 if ok else 1)
