#!/usr/bin/env python3
"""Writes data/lean_init_names.txt from the output of data/lean_init_names.lean.

Usage (from crates/oxilean-elab):
    lean data/lean_init_names.lean          # writes init_names.txt (the pinned Lean v4.37.0-rc1)
    python3 data/front_code.py init_names.txt > data/lean_init_names.txt

Kept: every public, non-internal constant of the modules under `Init` (what a Lean file has
without any `import`), except the declarations Lean generates for each inductive type or
definition (equation lemmas, `casesOn`, `noConfusion`, `below`, ... ; `rec` is kept).
Each line is `<length of the prefix shared with the line before>\t<rest of the name>`.
"""
import os
import re
import sys

def generated_pattern() -> "re.Pattern[str]":
    """The last components of generated and reserved names, from data/generated_suffixes.txt
    (the one table that src/verdict/names.rs reads too)."""
    here = os.path.dirname(os.path.abspath(__file__))
    with open(os.path.join(here, "generated_suffixes.txt"), encoding="utf-8") as f:
        rows = [r.strip() for r in f if r.strip() and not r.startswith("#")]
    alternatives = [re.escape(r).replace("N", "[0-9]+") if r.endswith("_N") else re.escape(r) for r in rows]
    return re.compile(r"\.(" + "|".join(alternatives) + r")$")


GENERATED = generated_pattern()
INNER = re.compile(r"\.(match_[0-9]+|proof_[0-9]+)\.")


def main() -> None:
    with open(sys.argv[1], encoding="utf-8") as f:
        names = sorted(
            {n for n in f.read().split("\n") if n and not GENERATED.search(n) and not INNER.search(n)}
        )
    out = sys.stdout
    out.write("# Constants of Lean v4.37.0-rc1's Init (front-coded; see data/front_code.py)\n")
    prev = ""
    for n in names:
        k = 0
        while k < len(prev) and k < len(n) and k < 99 and prev[k] == n[k]:
            k += 1
        out.write(f"{k}\t{n[k:]}\n")
        prev = n


if __name__ == "__main__":
    main()
