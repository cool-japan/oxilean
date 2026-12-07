#!/usr/bin/env python3
"""Check that each module's first-introduced pool records form one contiguous range in Init.ndjson.
usage: contiguity.py DUMPDIR OUT.tsv"""
import json, sys
if len(sys.argv) != 3:
    sys.stderr.write(__doc__ + "\n")
    sys.exit(2)
d, out = sys.argv[1], sys.argv[2]
mods = {}
order = []
for line in open(f"{d}/tables.private/module.jsonl"):
    r = json.loads(line); mods[r["module"]] = r["idx"]; order.append(r["module"])
name_mod = {}
for line in open(f"{d}/tables.private/constant.jsonl"):
    r = json.loads(line)
    if r["first"] and r["excluded"] is None:
        name_mod[r["name"]] = mods[r["module"]]
DECL = ("axiom", "def", "thm", "opaque", "quot", "inductive")
cnt = {"in": 0, "il": 0, "ie": 0}
last_mod = -1; decreases = 0; ndecl = 0; mixed = 0
ranges = {}  # mod -> [first decl idx, last decl idx, in_lo, in_hi, ie_lo, ie_hi]
pend = {"in": 0, "il": 0, "ie": 0}
with open(f"{d}/Init.ndjson") as f:
    f.readline()
    for line in f:
        r = json.loads(line)
        k = next(iter(r)) if len(r) == 1 else None
        if k in DECL:
            v = r[k]
            if k == "inductive":
                names = [t["name"] for t in v["types"]] + [c["name"] for c in v["ctors"]] + [x["name"] for x in v["recs"]]
            else:
                names = [v["name"]]
            ms = {name_mod.get(n, -1) for n in names}
            if len(ms) != 1: mixed += 1
            m = max(ms)
            if m < last_mod: decreases += 1
            last_mod = max(last_mod, m)
            rg = ranges.setdefault(m, [ndecl, ndecl, None, None, None, None, 0])
            rg[1] = ndecl; rg[6] += 1
            if pend["in"] < cnt["in"]:
                rg[2] = pend["in"] if rg[2] is None else rg[2]; rg[3] = cnt["in"]
            if pend["ie"] < cnt["ie"]:
                rg[4] = pend["ie"] if rg[4] is None else rg[4]; rg[5] = cnt["ie"]
            pend = dict(cnt)
            ndecl += 1
        else:
            for p in ("in", "il", "ie"):
                if p in r:
                    if r[p] != cnt[p] + (1 if p != "ie" else 0) and not (p == "ie" and r[p] == cnt[p]):
                        print("index gap", p, r[p], cnt[p]); sys.exit(1)
                    cnt[p] = r[p] + (0 if p != "ie" else 1)
                    break
with open(out, "w") as o:
    o.write("module_idx\tdecl_first\tdecl_last\tdecls\tin_lo\tin_hi\tie_lo\tie_hi\n")
    for m in sorted(ranges):
        o.write("\t".join(str(x) for x in [m] + ranges[m][:2] + [ranges[m][6]] + ranges[m][2:6]) + "\n")
print(f"decl_records={ndecl} decreases={decreases} mixed_module_records={mixed} modules_with_decls={len(ranges)} names_end={cnt['in']} exprs_end={cnt['ie']}")
