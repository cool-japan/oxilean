#!/usr/bin/env python3
"""check_determinism.py: gate G-5 of the library dump: two dump runs are byte-identical.

usage: check_determinism.py DUMP_DIR_1 DUMP_DIR_2

Recomputes the SHA-256 of every file listed in each directory's MANIFEST.tsv (the MANIFEST's own
hashes are not trusted) and compares path sets and hashes. Exit 0 identical, 1 otherwise.
"""
import hashlib
import os
import sys


def hashes(d):
    out = {}
    with open(os.path.join(d, "MANIFEST.tsv"), encoding="utf-8") as f:
        f.readline()
        for line in f:
            p = line.split("\t", 1)[0]
            h = hashlib.sha256()
            with open(os.path.join(d, p), "rb") as g:
                for chunk in iter(lambda: g.read(1 << 20), b""):
                    h.update(chunk)
            out[p] = h.hexdigest()
    return out


def main():
    if len(sys.argv) != 3:
        print(__doc__, file=sys.stderr)
        return 2
    a, b = hashes(sys.argv[1]), hashes(sys.argv[2])
    only = sorted(set(a) ^ set(b))
    diff = sorted(p for p in set(a) & set(b) if a[p] != b[p])
    ok = not only and not diff
    print(f"{'PASS' if ok else 'FAIL'}\tG-5\tfiles {len(a)} / {len(b)}; only in one run {len(only)} {only[:3]}; "
          f"differing {len(diff)} {diff[:3]}")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
