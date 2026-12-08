#!/usr/bin/env python3
"""Gate G-5 of wave E0 part 1g (dump-b): the D14 premise, judged from `librarydump premise` output.

`librarydump premise` (LD/Premise.lean) re-elaborates one toolchain module from its source and
writes `premise.<M>.json` (counts), `premise.<M>.tsv` (one row per constant and level) and
`premise.<M>.extensions.tsv`; it exits 0 whatever it found. This script turns those files into a
verdict. The premise holds for a module when:

- the module elaborated with 0 errors;
- every written `.olean` part (`.olean`, `.olean.server`, `.olean.private`) is byte-identical to the
  toolchain's;
- at both levels: `constNames` in the same order, 0 constants only on one side, 0 different (also
  not "only up to `Expr.eqv`"), every extension with the same number of entries;
- the `.tsv` agrees with the counts (every row `equal`, one row per compared constant), so a
  differing constant is named.

Usage: check_premise.py DIR MODULE... [--report FILE]
Exit 0: the premise holds for every module; 1: it does not (the differing constants are listed);
2: missing files.
"""
import argparse
import json
import os
import sys

LEVELS = ("private", "exported")


def check_module(d, mod, fails, lines):
    jp = os.path.join(d, "premise.%s.json" % mod)
    tp = os.path.join(d, "premise.%s.tsv" % mod)
    ep = os.path.join(d, "premise.%s.extensions.tsv" % mod)
    try:
        with open(jp, encoding="utf-8") as f:
            js = json.loads(f.read())
        with open(tp, encoding="utf-8") as f:
            rows = [l.rstrip("\n").split("\t") for l in f][1:]
        with open(ep, encoding="utf-8") as f:
            ext = [l.rstrip("\n").split("\t") for l in f][1:]
    except OSError as e:
        fails.append("%s: missing file: %s" % (mod, e))
        return False
    ok = True

    def bad(msg):
        nonlocal ok
        ok = False
        fails.append("%s: %s" % (mod, msg))

    if js.get("errors") != 0:
        bad("%s elaboration errors" % js.get("errors"))
    for part in js.get("olean_parts", []):
        if not part.get("identical"):
            bad("%s differs from the toolchain's (%s against %s bytes)"
                % (os.path.basename(part.get("part", "?")), part.get("bytes_written"),
                   part.get("bytes_toolchain")))
    if len(js.get("olean_parts", [])) != 3:
        bad("%d olean parts compared, 3 expected" % len(js.get("olean_parts", [])))
    for lvl in LEVELS:
        c = js.get(lvl, {})
        if not c.get("constNames_order_equal"):
            bad("%s: constNames order differs" % lvl)
        for k in ("different", "different_only_up_to_eqv", "only_in_original", "only_in_reproduced"):
            if c.get(k) != 0:
                bad("%s: %s = %s" % (lvl, k, c.get(k)))
        if c.get("equal") != c.get("constants_compared"):
            bad("%s: %s of %s constants equal" % (lvl, c.get("equal"), c.get("constants_compared")))
        if c.get("extensions_same_entry_count") != c.get("extensions_compared"):
            bad("%s: %s of %s extensions with the same entry count"
                % (lvl, c.get("extensions_same_entry_count"), c.get("extensions_compared")))
        lrows = [r for r in rows if r[0] == lvl]
        if len([r for r in lrows if r[3] != "only_original"]) != (c.get("constants_compared", -1)
                                                                + c.get("only_in_reproduced", 0)):
            bad("%s: %d rows for %s compared constants" % (lvl, len(lrows), c.get("constants_compared")))
        for r in lrows:
            if r[3] != "equal":
                bad("%s: %s %s %s %s" % (lvl, r[1], r[2], r[3], r[4] if len(r) > 4 else ""))
        for e in ext:
            if e[0] == lvl and e[4] != "same":
                bad("%s: extension %s has %s entries, the toolchain's %s" % (lvl, e[1], e[2], e[3]))
    lines.append("%s\t%s\tprivate %s/%s\texported %s/%s" % (
        mod, "HOLDS" if ok else "FAILS", js.get("private", {}).get("equal"),
        js.get("private", {}).get("constants_compared"), js.get("exported", {}).get("equal"),
        js.get("exported", {}).get("constants_compared")))
    return ok


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("dir")
    ap.add_argument("modules", nargs="+")
    ap.add_argument("--report")
    a = ap.parse_args()
    fails, lines = [], []
    missing = False
    for m in a.modules:
        before = len(fails)
        check_module(a.dir, m, fails, lines)
        if any("missing file" in f for f in fails[before:]):
            missing = True
    ok = not fails
    text = "\n".join(["G-5 premise: %s" % ("PASS" if ok else "FAIL")] + lines
                     + ["FAIL\t" + f for f in fails]) + "\n"
    sys.stdout.write(text)
    if a.report:
        with open(a.report, "w", encoding="utf-8") as f:
            f.write(text)
    if missing:
        return 2
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
