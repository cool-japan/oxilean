#!/usr/bin/env python3
"""The Lean options Lean's own build passes when it compiles Init and Std (gatekeeper GK-22).

Usage: lean_build_options.py --lean-src DIR [--format d-args|lines|report]

  --lean-src  the Lean repository at the pinned tag (the directory holding src/CMakeLists.txt and
              src/lakefile.toml.in)
  --format    d-args: `-D name=value` arguments on one line (what run_trees.sh passes to goldparse);
              lines: one `name=value` per line; report (default): the options with their source line,
              then the build flags that are not Lean options, each with the reason it does not apply.

The options are read from the build files, never written here:
  * src/CMakeLists.txt, every `string(APPEND LEAN_EXTRA_OPTS " -Dname=value")` (the options lake and
    leanmake pass to every `lean` process of the core libraries: `moreLeanArgs` of
    src/lakefile.toml.in, `LEAN_OPTS += LEAN_EXTRA_MAKE_OPTS` of stdlib.make.in / lean.mk.in);
  * src/lakefile.toml.in, every `leanOptions.<name> = <value>` (the package's options for every
    module it builds).
Everything else such a line carries is reported as not applicable: `-s40000` (a thread stack size
of the `lean` executable, not an option), `-DwarningAsError=true` (LEAN_EXTRA_MAKE_OPTS under
WFAIL; it turns warnings into errors and does not change elaboration), lake's `--wfail` (the same
for lake), and the stage-0 overrides of src/stdlib_flags.h (`#if LEAN_IS_STAGE0`, not the stage
that built the shipped library).

Exit status: 0, or 2 when a build file is missing or no option was found (the build files moved).
"""
import argparse
import os
import re
import sys

APPEND = re.compile(r'string\(APPEND\s+(LEAN_EXTRA_OPTS|LEAN_EXTRA_MAKE_OPTS|LEAN_EXTRA_LAKE_OPTS)\s+"([^"]*)"\)')
LAKE_OPT = re.compile(r"^\s*leanOptions\.([A-Za-z0-9_.]+)\s*=\s*(\S+)\s*$")


def read_lines(path):
    if not os.path.isfile(path):
        sys.stderr.write(f"lean_build_options: {path} not found\n")
        sys.exit(2)
    with open(path, encoding="utf-8") as fh:
        return fh.read().splitlines()


def collect(lean_src):
    """([(name, value, source)], [(flag, source, reason)])."""
    opts, other = [], []
    cm = os.path.join(lean_src, "src", "CMakeLists.txt")
    for no, line in enumerate(read_lines(cm), 1):
        m = APPEND.search(line)
        if not m:
            continue
        var, text = m.group(1), m.group(2)
        for tok in text.split():
            src = f"src/CMakeLists.txt:{no} ({var})"
            if var == "LEAN_EXTRA_OPTS" and tok.startswith("-D") and "=" in tok:
                name, value = tok[2:].split("=", 1)
                opts.append((name, value, src))
            elif tok.startswith("-D") and "=" in tok:
                other.append((tok, src, "warnings become errors (WFAIL); elaboration is unchanged"))
            elif tok.startswith("-s"):
                other.append((tok, src, "thread stack size of the lean executable, not a Lean option"))
            elif tok.startswith("${"):
                continue
            else:
                other.append((tok, src, "a lake flag, not a Lean option"))
    lk = os.path.join(lean_src, "src", "lakefile.toml.in")
    for no, line in enumerate(read_lines(lk), 1):
        m = LAKE_OPT.match(line)
        if m:
            opts.append((m.group(1), m.group(2).strip('"'), f"src/lakefile.toml.in:{no} (leanOptions)"))
    flags = os.path.join(lean_src, "src", "stdlib_flags.h")
    if os.path.isfile(flags):
        for no, line in enumerate(read_lines(flags), 1):
            if "opts.update" in line and not line.strip().startswith("//"):
                other.append((line.strip(), f"src/stdlib_flags.h:{no}",
                              "stage-0 override (#if LEAN_IS_STAGE0), not the stage that built the library"))
    return opts, other


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--lean-src", required=True)
    ap.add_argument("--format", choices=["d-args", "lines", "report"], default="report")
    a = ap.parse_args()
    opts, other = collect(a.lean_src)
    if not opts:
        sys.stderr.write("lean_build_options: no option found in the build files\n")
        return 2
    if a.format == "d-args":
        print(" ".join(f"-D {n}={v}" for n, v, _ in opts))
    elif a.format == "lines":
        for n, v, _ in opts:
            print(f"{n}={v}")
    else:
        for n, v, s in opts:
            print(f"option\t{n}={v}\t{s}")
        for f, s, why in other:
            print(f"not-applicable\t{f}\t{s}\t{why}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
