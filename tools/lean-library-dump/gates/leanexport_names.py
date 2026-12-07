#!/usr/bin/env python3
"""leanexport_names.py: the dump's top-level constant list, for LeanExport's own export of it.

usage: leanexport_names.py DUMP_DIR OUT_FILE

Writes the names the private-level dump passed to `dumpConstantE`, in its order (LD/Run.lean,
`constantList`: the first row of every name, in module order and position order, without the
excluded ones), one canonical name (compressed JSON component array) per line, from
tables.private/constant.jsonl and the name pools of the private export and its extra file
(`<root>.ndjson`, `<root>.extra.ndjson`, the root read from root-module.txt).
`libraryprobe leanexport --names OUT_FILE` then has LeanExport write that list (gatekeeper GK-1 (d)).
"""
import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import dumpfiles  # noqa: E402


def names_of(paths):
    names = [[]]
    for p in paths:
        with open(p, encoding="utf-8") as f:
            for line in f:
                if not line.startswith('{"in":'):
                    continue
                d = json.loads(line)
                if d["in"] != len(names):
                    raise SystemExit(f"{p}: name index {d['in']} out of order")
                if "str" in d:
                    names.append(names[d["str"]["pre"]] + [d["str"]["str"]])
                else:
                    names.append(names[d["num"]["pre"]] + [d["num"]["i"]])
    return names


def main():
    if len(sys.argv) != 3:
        print(__doc__, file=sys.stderr)
        return 64
    dump, out = sys.argv[1:]
    names = names_of([dumpfiles.export_file(dump, "private"), dumpfiles.extra_file(dump, "private")])
    seen = set()
    n = 0
    with open(os.path.join(dump, "tables.private", "constant.jsonl"), encoding="utf-8") as f, \
            open(out, "w", encoding="utf-8") as o:
        for line in f:
            r = json.loads(line)
            key = json.dumps(names[r["name"]], ensure_ascii=False, separators=(",", ":"))
            if key in seen:
                continue
            seen.add(key)
            if r["excluded"] is None:
                o.write(key + "\n")
                n += 1
    print(f"names {n}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
