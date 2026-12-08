#!/usr/bin/env python3
"""Second route for the declaration positions used for Std (the .ilean `definition` of build_gs_lists.ilean_lines):
on Init, where the dump's decl_range table also exists, both must give the same line for every name that both
have.  Usage: check_attribution.py --library DIR --lean-lib DIR --src-lean DIR"""
import argparse, os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from gs_common import NamePool
from build_gs_lists import read_init_constants, ilean_lines, source_modules
ap = argparse.ArgumentParser()
ap.add_argument("--library", required=True)
ap.add_argument("--lean-lib", required=True)
ap.add_argument("--src-lean", required=True)
a = ap.parse_args()
pool = NamePool()
pool.read(os.path.join(a.library, "Init.ndjson"))
pool.read(os.path.join(a.library, "Init.extra.ndjson"))
_, ranges, _ = read_init_constants(a.library, pool)
from gs_common import name_key
agree = differ = only_il = only_dr = 0
sample = []
for parts, src, umb in source_modules(a.src_lean):
    if src != "init":
        continue
    mk = name_key(parts)
    il = ilean_lines(a.lean_lib, parts)
    dr = ranges.get(mk, {})
    for k, line in il.items():
        if k in dr:
            if dr[k] == line:
                agree += 1
            else:
                differ += 1
                if len(sample) < 5:
                    sample.append((parts, k, line, dr[k]))
        else:
            only_il += 1
    only_dr += sum(1 for k in dr if k not in il)
print(f"names with both: agree {agree}, differ {differ}; only in .ilean {only_il}; only in decl_range {only_dr}")
for s in sample:
    print("  differ", s)
sys.exit(1 if differ else 0)
