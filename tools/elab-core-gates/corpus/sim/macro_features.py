#!/usr/bin/env python3
"""Wave E0 step 4d, input generator: the syntax a reached macro PRODUCES, read from the defining command's tree.

Usage: macro_features.py --census inputs/macro_census.tsv --trees DIR --out inputs/macro_expansions.tsv

For every `template` and `program` macro of the census (the macros the yardstick's commands expand, part 1e)
the defining command is read from the Init trees (part 1h) and the node kinds of the syntax the macro produces
are counted:
  - the right-hand side of each rule: the part after `=>` of every `matchAlt`, the `macroRhs` of a `macro`, the
    term after `=>` of a `notation` / mixfix command (a notation's right-hand side is the produced term itself);
  - of a `macro`/`macro_rules` right-hand side only what lies inside a syntax quotation (a node kind ending in
    `quot`, `quotSeq`...): for a program macro the surrounding Lean code (`do`, `let`, calls) runs inside the
    macro and produces nothing;
  - antiquotations (`$x`, `$(code)`) are skipped with everything below them: they splice what the user wrote
    (or Lean code), they do not produce syntax of their own.
Output TSV (sorted, no time stamp): decl, class, syntax_kind, module, cmd, kind, count.  A decl whose rules produce
no node (a mixfix `infixr ... => And`, whose right-hand side is an identifier) has the single row kind `-`.
"""
import argparse
import collections
import csv
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
from gs_common import read_tree, sexp, walk  # noqa: E402


def is_quot(kind):
    return re.search(r"(^|\.)quot[A-Za-z]*$", kind) is not None


def rhs_roots(root):
    outs = []
    for n in walk(root):
        if n[0] == "Lean.Parser.Command.macroRhs" and len(n) > 1:
            outs.append(("rhs", n[1]))
        elif n[0] == "Lean.Parser.Term.matchAlt":
            kids = n[1:]
            for i, k in enumerate(kids):
                if k == '"=>"' and i + 1 < len(kids):
                    outs.append(("rhs", kids[i + 1]))
        elif n[0] in ("Lean.Parser.Command.mixfix", "Lean.Parser.Command.notation"):
            kids = n[1:]
            for i, k in enumerate(kids):
                if k == '"=>"' and i + 1 < len(kids):
                    outs.append(("whole", kids[i + 1]))
    return outs


def produced(tree):
    kinds = collections.Counter()

    def collect(n, inside):
        if not isinstance(n, list):
            return
        k = n[0]
        if isinstance(k, str) and "antiquot" in k:
            return
        q = isinstance(k, str) and is_quot(k)
        if inside and isinstance(k, str) and not q:
            kinds[k] += 1
        for ch in n[1:]:
            collect(ch, inside or q)

    for how, r in rhs_roots(sexp(tree)):
        collect(r, how == "whole")
    return kinds


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--census", required=True)
    ap.add_argument("--trees", required=True)
    ap.add_argument("--out", required=True)
    a = ap.parse_args()
    rows = []
    cache = {}
    with open(a.census, encoding="utf-8") as fh:
        for r in csv.DictReader(fh, delimiter="\t"):
            if r["class"] not in ("template", "program"):
                continue
            idx, _kind, _ = r["defining_command"].split(":", 2)
            key = (r["module"], idx)
            if key not in cache:
                tr = read_tree(a.trees, r["module"].split("."))
                if tr is None:
                    sys.stderr.write(f"no tree for {r['module']}\n")
                    return 2
                cmd = [c for c in tr[1] if str(c["i"]) == idx]
                if len(cmd) != 1:
                    sys.stderr.write(f"command {idx} of {r['module']} not found\n")
                    return 2
                cache[key] = produced(cmd[0]["tree"])
            ks = cache[key] or {"-": 1}
            for kind, cnt in ks.items():
                rows.append((r["decl"], r["class"], r["syntax_kind"], r["module"], idx, kind, cnt))
    rows = sorted(set(rows), key=lambda x: tuple(str(c).encode("utf-8") for c in x))
    tmp = a.out + ".tmp"
    with open(tmp, "w", encoding="utf-8", newline="\n") as fh:
        fh.write("decl\tclass\tsyntax_kind\tmodule\tcmd\tkind\tcount\n")
        for r in rows:
            fh.write("\t".join(str(c) for c in r) + "\n")
    os.replace(tmp, a.out)
    print(f"macros={len({r[0] for r in rows})} rows={len(rows)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
