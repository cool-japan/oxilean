#!/usr/bin/env python3
"""No built-in location in the corpus-side gate scripts (user decision 4): every script takes its paths as
arguments or environment variables.

Usage: check_no_paths.py [--list] FILE...

A line fails when it names a machine path (`/Users/`, `/home/`, `/private/`, `/tmp/`, `~/`, `$HOME`,
`expanduser` of a literal `~`), the corpus directory or one of its fixed parts (`oxilean-corpus`, `elab-core/`,
the toolchain directory `lean-4.37`, the dump directory `library-4.37`) or a lock or guard script by its path
(`…/leanlock.sh`, `…/memguard.sh`, `…/cargolock.sh`, `bin/…`; the bare name in a usage text or an option named
after one, such as `--memguard`, is not a path).  The `#!` line is not checked.  With --list it prints every
file with its line count.
Exit 0 when no line fails, 1 otherwise, 2 on usage errors.
"""
import re
import sys

PATTERN = re.compile(r"/Users/|/home/|/private/|/tmp/|~/|\$HOME|\$\{HOME|expanduser\(\s*['\"]~|oxilean-corpus|elab-core/|"
                     r"lean-4\.37|library-4\.37|/(leanlock|memguard|cargolock)\.sh|bin/(leanlock|memguard|cargolock)")


def main():
    args = sys.argv[1:]
    listing = False
    if args and args[0] == "--list":
        listing, args = True, args[1:]
    if not args:
        sys.stderr.write(__doc__)
        return 2
    bad = 0
    for path in args:
        with open(path, encoding="utf-8") as fh:
            lines = fh.read().split("\n")
        n = len(lines) - (1 if lines and lines[-1] == "" else 0)
        hits = [(i + 1, ln) for i, ln in enumerate(lines) if not (i == 0 and ln.startswith("#!")) and PATTERN.search(ln)]
        for no, ln in hits:
            print(f"PATH\t{path}:{no}\t{ln.strip()[:160]}")
        bad += len(hits)
        if listing:
            print(f"FILE\t{n}\t{path}")
    print(f"NO-PATHS: {'PASS' if not bad else 'FAIL'} ({len(args)} files, {bad} lines with a built-in location)")
    return 0 if not bad else 1


if __name__ == "__main__":
    sys.exit(main())
