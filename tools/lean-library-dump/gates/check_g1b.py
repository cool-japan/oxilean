#!/usr/bin/env python3
"""check_g1b.py: gate G-1b of a layered dump (RECORDS.md section 3): the per-module data of a base
module does not depend on the environment it is loaded in.
usage: check_g1b.py GATE_DIR BASE_GATE_DIR BASE_MODULES [--report FILE] [--levels L,…]
  GATE_DIR       the layered dump's gate (the probe of the canonical environment, `--base-root`)
  BASE_GATE_DIR  the base's gate (the probe of the base's own environment)
  BASE_MODULES   the base dump's modules.txt
Rule (fixed before the first run): from GATE_DIR/expected-tables.<level>.tsv every row whose module
column is one of BASE_MODULES; from BASE_GATE_DIR/expected-tables.<level>.tsv every row whose module
is not `*` (environment totals are not per-module data). The two sets of whole lines (table, level,
module, key, count, accessor) must be equal, in both directions, at every level, the `sem:` rows
(`sem:constant_by_module_idx` among them) included. Exit 0 equal, 1 otherwise, 2 usage.
"""
import os
import sys


def rows(path, keep):
    out = set()
    with open(path, encoding="utf-8") as f:
        header = f.readline().rstrip("\n").split("\t")
        mcol = header.index("module")
        for line in f:
            line = line.rstrip("\n")
            if line and keep(line.split("\t")[mcol]):
                out.add(line)
    return out


def main() -> int:
    args = sys.argv[1:]
    report = None
    levels = ["private", "exported", "server"]
    if "--report" in args:
        k = args.index("--report"); report = args[k + 1]; args = args[:k] + args[k + 2:]
    if "--levels" in args:
        k = args.index("--levels"); levels = args[k + 1].split(","); args = args[:k] + args[k + 2:]
    if len(args) != 3:
        print(__doc__, file=sys.stderr)
        return 2
    gate, bgate, bmods = args
    with open(bmods, encoding="utf-8") as f:
        base = {line.strip() for line in f if line.strip()}
    lines = []
    ok = True
    for lvl in levels:
        canon = rows(os.path.join(gate, f"expected-tables.{lvl}.tsv"), lambda m: m in base)
        own = rows(os.path.join(bgate, f"expected-tables.{lvl}.tsv"), lambda m: m != "*")
        only_c = sorted(canon - own)
        only_b = sorted(own - canon)
        tabs = sorted({x.split("\t")[0] for x in only_c + only_b})
        passed = not only_c and not only_b and len(own) > 0
        ok = ok and passed
        lines.append(f"{'PASS' if passed else 'FAIL'}\tG-1b\t{lvl}: base-module rows canonical {len(canon)} / base gate "
                     f"{len(own)}; only canonical {len(only_c)}, only base {len(only_b)}; tables {tabs[:8]}")
        for x in (only_c[:5] + only_b[:5]):
            lines.append(f"  {x}")
    lines.append(f"RESULT\t{'PASS' if ok else 'FAIL'}\tG-1b")
    print("\n".join(lines))
    if report:
        with open(report, "w", encoding="utf-8") as f:
            f.write("\n".join(lines) + "\n")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
