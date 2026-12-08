#!/usr/bin/env python3
"""Gate for olean_reader.py: the reader's rows for Init must equal the dump's `constant` table exactly
(module, pos, name, kind, first, excluded), the module order must equal modules.txt, and the reader's distinct Std
names must equal the independent route of part 1h (gate/hash/route2/std-dir.txt, names from a filesystem walk).
With --std-library (Std's layered dump over the Init dump, RECORDS.md section 3) the reader's Std rows must also
equal Std's `constant` table row by row and its Std module order Std's `module` table.
Usage: check_olean_reader.py --library DIR --reader-out FILE --std-names FILE [--init-names FILE]
                             [--std-library DIR]"""
import argparse, csv, os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from gs_common import NamePool, jsonl, name_key

ap = argparse.ArgumentParser()
ap.add_argument("--library", required=True)
ap.add_argument("--reader-out", required=True)
ap.add_argument("--std-names", required=True)
ap.add_argument("--init-names", required=True)
ap.add_argument("--std-library")
a = ap.parse_args()
pool = NamePool()
pool.read(os.path.join(a.library, "Init.ndjson"))
pool.read(os.path.join(a.library, "Init.extra.ndjson"))
t = os.path.join(a.library, "tables.private")
want = []
for r in jsonl(os.path.join(t, "constant.jsonl")):
    want.append((".".join(str(x) for x in pool.parts(r["module"])), r["pos"], pool.key(r["name"]), r["kind"],
                 1 if r["first"] else 0, r["excluded"] or ""))
want.sort(key=lambda r: (r[0].encode(), r[1]))
got, std, std_rows = [], set(), []
init = set()
with open(a.reader_out, encoding="utf-8") as fh:
    for r in csv.DictReader(fh, delimiter="\t"):
        top = r["module"].split(".")[0]
        if top == "Init":
            got.append((r["module"], int(r["pos"]), r["name"], r["kind"], int(r["first"]), r["excluded"]))
            init.add(r["name"])
        elif top == "Std":
            std.add(r["name"])
            std_rows.append((r["module"], int(r["pos"]), r["name"], r["kind"], int(r["first"]), r["excluded"]))
bad = 0
if len(want) != len(got):
    print("FAIL row count", len(want), len(got)); bad += 1
diff = [(x, y) for x, y in zip(want, got) if x != y]
print("init rows", len(got), "differing", len(diff))
for x, y in diff[:5]:
    print(" want", x, "\n  got", y)
bad += bool(diff)
# the module order
mods = [name_key(p) for p in (pool.parts(r["module"]) for r in jsonl(os.path.join(t, "module.jsonl")))]
order = [l.strip() for l in open(a.reader_out + ".order", encoding="utf-8")]
init_order = [m for m in order if m.startswith('["Init"')]
print("module order equal modules.txt:", init_order == mods)
bad += init_order != mods
sn = set(l.strip() for l in open(a.std_names, encoding="utf-8") if l.strip())
print("std distinct names", len(std), "route2", len(sn), "equal", std == sn)
bad += std != sn
inn = set(l.strip() for l in open(a.init_names, encoding="utf-8") if l.strip())
print("init distinct names", len(init), "route2", len(inn), "equal", init == inn)
bad += init != inn
if a.std_library:
    spool = NamePool()
    spool.read(os.path.join(a.std_library, "Std.ndjson"))
    spool.read(os.path.join(a.std_library, "Std.extra.ndjson"))
    st = os.path.join(a.std_library, "tables.private")
    swant = []
    for r in jsonl(os.path.join(st, "constant.jsonl")):
        swant.append((".".join(str(x) for x in spool.parts(r["module"])), r["pos"], spool.key(r["name"]), r["kind"],
                      1 if r["first"] else 0, r["excluded"] or ""))
    swant.sort(key=lambda r: (r[0].encode(), r[1]))
    sdiff = [(x, y) for x, y in zip(swant, std_rows) if x != y]
    print("std rows", len(std_rows), "dump", len(swant), "differing", len(sdiff))
    for x, y in sdiff[:5]:
        print(" want", x, "\n  got", y)
    bad += bool(sdiff) or len(swant) != len(std_rows)
    smods = [name_key(p) for p in (spool.parts(r["module"]) for r in jsonl(os.path.join(st, "module.jsonl")))]
    std_order = [m for m in order if m.startswith('["Std"')]
    print("std module order equal the Std dump's module table:", std_order == smods)
    bad += std_order != smods
print("RESULT", "PASS" if not bad else "FAIL")
sys.exit(1 if bad else 0)
