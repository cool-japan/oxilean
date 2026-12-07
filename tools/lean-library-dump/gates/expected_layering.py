#!/usr/bin/env python3
"""expected_layering.py: the expected classes of a layered dump's constant-hash gate (CONST-HASH,
RECORDS.md section 10), computed from the probe's files alone, before the dump is read.
usage: expected_layering.py GATE_DIR OUT_JSON --base-gate GATE_DIR… --base-modules FILE…
  GATE_DIR       the layered dump's gate: the probe of the canonical environment (bases' roots,
                 then the root): const-hash/<level>.tsv, the constant lists (init-constants.tsv,
                 exported-constants.tsv, server-constants.tsv) and the excluded lists
  --base-gate    a base's gate directory (its probe's const-hash/<level>.tsv), lowest first
  --base-modules a base dump's modules.txt (ownership: a name is owned by the dump when its first
                 row in the constant list is in a module of no base)
Every constant of Lean's canonical environment is put into exactly one class:
  own        owned and not excluded: the dump's export must hold it with equal hashes
  excluded   in the probe's excluded list (`isUnsafe`, `isUnsafeRecName?`), owned or not
  base_same  owned by a base, its hash line equal to the base gate's line
  base_replaced  owned by a base, its line differs from the base's: the canonical environment
             resolves the name to another module's copy (Lean keeps the last subsuming copy,
             `resolveImportedEntry`, Lean/Environment.lean:2707-2714); listed by name with the
             fields that differ
  base_missing  owned by a base but absent from the base's hash file (expected 0)
Exit 0 when written (and base_missing is 0), 1 otherwise, 2 usage.
"""
import json
import os
import sys

M = (1 << 64) - 1
P = 0x100000001b3


def mix(h, x):
    h = ((h ^ x) * P) & M
    return h ^ (h >> 29)


def mixs(tag, xs):
    h = tag
    for x in xs:
        h = mix(h, x)
    return h


def hstr(s):
    h = 0xcbf29ce484222325
    for b in s.encode("utf-8"):
        h = ((h ^ b) * P) & M
    return h


def name_hash(key_text):
    """The probe's `hname` of a name key (as check_const_hash.py's read_excluded)."""
    h = 1
    for c in json.loads(key_text):
        h = mixs(3, [h, c & M]) if isinstance(c, int) else mixs(2, [h, hstr(c)])
    return h


LEVELS = {
    "private": ("init-constants.tsv", "excluded-unsafe.tsv"),
    "exported": ("exported-constants.tsv", "excluded-unsafe.exported.tsv"),
    "server": ("server-constants.tsv", "excluded-unsafe.server.tsv"),
}
FIELDS = ["kind", "levelParams", "type", "value", "rest"]


def read_hash(path):
    out = {}
    with open(path, encoding="utf-8") as f:
        for line in f:
            p = line.rstrip("\n").split("\t")
            out[int(p[0], 16)] = p
    return out


def main() -> int:
    args = sys.argv[1:]
    pos, bgates, bmods = [], [], []
    i = 0
    while i < len(args):
        if args[i] == "--base-gate" and i + 1 < len(args):
            bgates.append(args[i + 1]); i += 2
        elif args[i] == "--base-modules" and i + 1 < len(args):
            bmods.append(args[i + 1]); i += 2
        else:
            pos.append(args[i]); i += 1
    if len(pos) != 2 or not bgates or not bmods:
        print(__doc__, file=sys.stderr)
        return 2
    gate, out = pos
    base_mods = set()
    for b in bmods:
        with open(b, encoding="utf-8") as f:
            base_mods.update(line.strip() for line in f if line.strip())
    res = {}
    ok = True
    for level, (clist, xlist) in LEVELS.items():
        cpath = os.path.join(gate, clist)
        if not os.path.exists(cpath):
            res[level] = "no constant list"
            continue
        first = {}
        with open(cpath, encoding="utf-8") as f:
            header = f.readline().rstrip("\n").split("\t")
            col = {c: k for k, c in enumerate(header)}
            for line in f:
                r = line.rstrip("\n").split("\t")
                first.setdefault(r[col["name"]], r[col["module"]])
        owned = {name_hash(n) for n, m in first.items() if m not in base_mods}
        excluded = set()
        with open(os.path.join(gate, xlist), encoding="utf-8") as f:
            f.readline()
            for line in f:
                excluded.add(name_hash(line.split("\t", 1)[0]))
        canon = read_hash(os.path.join(gate, "const-hash", f"{level}.tsv"))
        base = {}
        for bg in bgates:
            base.update(read_hash(os.path.join(bg, "const-hash", f"{level}.tsv")))
        cls = {"own": 0, "excluded": 0, "base_same": 0, "base_replaced": 0, "base_missing": 0}
        replaced = []
        missing = []
        for h, line in canon.items():
            if h in excluded:
                cls["excluded"] += 1
            elif h in owned:
                cls["own"] += 1
            elif h not in base:
                cls["base_missing"] += 1
                missing.append(line[12])
            elif base[h] == line:
                cls["base_same"] += 1
            else:
                cls["base_replaced"] += 1
                b = base[h]
                diff = [FIELDS[k] for k in range(5) if (k == 0 and b[1] != line[1]) or (k > 0 and b[k + 1] != line[k + 1])]
                replaced.append({"name": line[12], "differs": diff})
        res[level] = {"constants": len(canon), **cls, "replaced": sorted(replaced, key=lambda x: x["name"]),
                      "base_missing_names": sorted(missing)[:20]}
        ok = ok and cls["base_missing"] == 0
        print(f"{level}\tconstants {len(canon)} = own {cls['own']} + excluded {cls['excluded']} + base_same "
              f"{cls['base_same']} + base_replaced {cls['base_replaced']} + base_missing {cls['base_missing']}; "
              f"replaced {[r['name'] for r in replaced]}")
    with open(out, "w", encoding="utf-8") as f:
        json.dump(res, f, indent=1, sort_keys=True)
        f.write("\n")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
