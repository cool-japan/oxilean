#!/usr/bin/env python3
"""G-4 expectation, computed from the probe's files only (before the export is read).
usage: expected_export.py GATE_DIR OUT_JSON [--level private|exported] [--base-modules FILE]…
The export holds every constant of the probe's constant list once (a name realized in several
modules is one constant of the environment) except those of the probe's excluded list
(`isUnsafe`, `isUnsafeRecName?`). Private: `init-constants.tsv` and `excluded-unsafe.tsv`;
exported: `exported-constants.tsv` and `excluded-unsafe.exported.tsv`.
--base-modules FILE (a base dump's `modules.txt`, repeatable; a layered dump, RECORDS.md section
3): the export holds only the constants the dump OWNS, the names whose first row (in the order of
the probe's list, which is the environment's module order) is in a module of no base. Without it
every name is owned (the behaviour of a dump without a base). Writes the expected count, per kind,
to OUT_JSON; with bases also the owned and base-owned name counts and the excluded split.
"""
import collections
import json
import os
import sys


def read_rows(path):
    with open(path, encoding="utf-8") as f:
        header = f.readline().rstrip("\n").split("\t")
        col = {c: i for i, c in enumerate(header)}
        for line in f:
            r = line.rstrip("\n").split("\t")
            yield r[col["name"]], r[col["module"]], r[col["kind"]]


def main() -> int:
    args = sys.argv[1:]
    level = "private"
    bases = []
    pos = []
    i = 0
    while i < len(args):
        if args[i] == "--level" and i + 1 < len(args):
            level = args[i + 1]
            i += 2
        elif args[i] == "--base-modules" and i + 1 < len(args):
            bases.append(args[i + 1])
            i += 2
        else:
            pos.append(args[i])
            i += 1
    if len(pos) != 2 or level not in ("private", "exported"):
        print(__doc__, file=sys.stderr)
        return 64
    gate, out = pos
    base_mods = set()
    for b in bases:
        with open(b, encoding="utf-8") as f:
            base_mods.update(line.strip() for line in f if line.strip())
    clist = "init-constants.tsv" if level == "private" else "exported-constants.tsv"
    xlist = "excluded-unsafe.tsv" if level == "private" else "excluded-unsafe.exported.tsv"
    kinds = {}
    first_mod = {}
    rows = 0
    for n, m, k in read_rows(os.path.join(gate, clist)):
        rows += 1
        if n not in first_mod:
            first_mod[n] = m
            kinds[n] = k
    owned = {n for n, m in first_mod.items() if m not in base_mods}
    excluded = set()
    with open(os.path.join(gate, xlist), encoding="utf-8") as f:
        f.readline()
        for line in f:
            excluded.add(line.split("\t", 1)[0])
    missing = excluded - set(kinds)
    if missing:
        print(f"excluded names not in the constant list: {len(missing)}", file=sys.stderr)
        return 1
    own_excluded = excluded & owned
    per_kind = collections.Counter(kinds[n] for n in owned if n not in excluded)
    res = {
        "distinct_constants": len(kinds),
        "excluded": len(excluded),
        "expected_export_constants": len(owned) - len(own_excluded),
        "per_kind": dict(sorted(per_kind.items())),
    }
    if level != "private":
        res["level"] = level
    if bases:
        res.update({
            "base_modules": len(base_mods),
            "constant_rows": rows,
            "owned_names": len(owned),
            "base_owned_names": len(kinds) - len(owned),
            "owned_excluded": len(own_excluded),
            "base_excluded": len(excluded) - len(own_excluded),
        })
    with open(out, "w", encoding="utf-8") as f:
        json.dump(res, f, indent=1, sort_keys=True)
        f.write("\n")
    print(json.dumps(res, sort_keys=True))
    return 0


if __name__ == "__main__":
    sys.exit(main())
