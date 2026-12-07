#!/usr/bin/env python3
"""expected_modules.py: the modules of a library by Lake's rule, from the file listing (gate G-L1 (b)
of a layered dump, RECORDS.md section 3), written before the dump runs.
usage: expected_modules.py LIB_DIR ROOT OUT [--reached FILE]
  LIB_DIR  the toolchain's lib/lean (the .olean files of the built libraries)
  ROOT     the library's root module (`Std`)
  OUT      one name key per line (JSON array of the components), sorted
  --reached  a module list (one name key per line, e.g. the probe's init-modules.txt); the modules of
           the library that it does not hold (orphans) are counted and listed on stdout
Lake's `LeanLibConfig.isLocalModule` (src/lake/Lake/Config/LeanLibConfig.lean:135-137) with the
default globs (`Glob.andSubmodules root`, which Lean's own src/lakefile.toml.in gives `Std`): a module
belongs to the library when its name is ROOT or has ROOT as a prefix. A module name is the .olean's
path below LIB_DIR with `/` read as `.`; the files are listed, not read.
"""
import json
import os
import sys


def main() -> int:
    args = sys.argv[1:]
    reached = None
    if "--reached" in args:
        k = args.index("--reached")
        reached = args[k + 1]
        args = args[:k] + args[k + 2:]
    if len(args) != 3:
        print(__doc__, file=sys.stderr)
        return 2
    lib, root, out = args
    rootc = root.split(".")
    mods = []
    for d, _, files in os.walk(lib):
        for fn in files:
            if not fn.endswith(".olean"):
                continue
            rel = os.path.relpath(os.path.join(d, fn[:-len(".olean")]), lib)
            comps = rel.split(os.sep)
            if comps[:len(rootc)] == rootc:
                mods.append(json.dumps([int(c) if c.isdigit() else c for c in comps], separators=(",", ":"), ensure_ascii=False))
    mods.sort()
    with open(out, "w", encoding="utf-8") as f:
        f.write("".join(m + "\n" for m in mods))
    print(f"MODULES\troot={root}\tfiles={len(mods)}")
    if reached is not None:
        with open(reached, encoding="utf-8") as f:
            r = {line.strip() for line in f if line.strip()}
        orphans = [m for m in mods if m not in r]
        print(f"ORPHANS\t{len(orphans)}\t{orphans[:10]}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
