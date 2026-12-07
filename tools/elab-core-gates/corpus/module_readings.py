#!/usr/bin/env python3
"""The counts of the three exclusion readings of the second corpus (gatekeeper GK-23; corpus result, open
point 2), all from one list, gs/declarations.tsv.

Usage: module_readings.py --gs DIR [--json FILE]

  per command (the default reading, what the lists do): a reason excludes the declarations of its command;
      counted: measurable rows, measurable rows whose grind_attribute is 0, and the modules that keep at
      least one measurable row;
  module level, every reason and the grind attribute: plan D14 read literally, a module with any excluded
      row is excluded whole; counted: the modules where no row has a reason or the grind attribute, and
      their rows;
  module level without the grind attribute: the same with the grind attribute not excluding.
Rows are every row of declarations.tsv (duplicate copies included, as the per-module counts of
modules.tsv).  Prints one line per reading; with --json also writes them as a JSON object.
"""
import argparse
import collections
import csv
import json
import os
import sys


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--gs", required=True)
    ap.add_argument("--json")
    a = ap.parse_args()
    rows = collections.Counter()
    tainted_all = set()
    tainted_reason = set()
    meas_mods = set()
    meas = meas_no_grind = 0
    with open(os.path.join(a.gs, "declarations.tsv"), encoding="utf-8", newline="") as fh:
        for r in csv.DictReader(fh, delimiter="\t"):
            m = r["module"]
            rows[m] += 1
            if r["reasons"]:
                tainted_reason.add(m)
                tainted_all.add(m)
            if r["grind_attribute"] == "1":
                tainted_all.add(m)
            if r["measurable"] == "1":
                meas += 1
                meas_mods.add(m)
                if r["grind_attribute"] == "0":
                    meas_no_grind += 1
    out = {
        "per_command": {"measurable_rows": meas, "measurable_rows_without_grind_attribute": meas_no_grind,
                        "modules_with_measurable_rows": len(meas_mods)},
        "module_level_every_reason": {"modules": sum(1 for m in rows if m not in tainted_all),
                                      "rows": sum(n for m, n in rows.items() if m not in tainted_all)},
        "module_level_without_grind": {"modules": sum(1 for m in rows if m not in tainted_reason),
                                       "rows": sum(n for m, n in rows.items() if m not in tainted_reason)},
    }
    for k, v in out.items():
        print("reading\t" + k + "\t" + "\t".join(f"{a_}={b:,}" for a_, b in v.items()))
    if a.json:
        with open(a.json, "w", encoding="utf-8") as fh:
            json.dump(out, fh, indent=1, sort_keys=True)
            fh.write("\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
