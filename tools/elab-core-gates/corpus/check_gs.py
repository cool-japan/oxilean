#!/usr/bin/env python3
"""Gates G-2 (counts against expectations written before the run) and the cross-checks of step 4a.

Usage: check_gs.py --gs DIR --macros-tsv FILE [--literal-gs DIR] [--readings-json FILE]
Every expected number below was written into the PROGRESS log (2026-12-06 13:05) before any script of this
agent ran; its source is named next to it.  Exit status 1 when any check fails."""
import argparse
import collections
import csv
import json
import os
import sys


EXPECT = [
    # (what, expected, source)
    ("init modules", 678, "677 tree files + umbrella Init.lean (src/lean)"),
    ("std modules", 504, "503 tree files + umbrella Std.lean; lib/lean/Std has 503 .olean"),
    ("init modules with tree", 677, "trees/files.txt"),
    ("std modules with tree", 503, "trees/files.txt"),
    ("init constant rows", 69587, "dump-a COUNTS (constNames rows)"),
    ("init first rows (distinct names)", 69422, "dump-a: 69,422 distinct constants"),
    ("init duplicate-copy rows", 165, "dump-a: 120 names in 2+ modules, 165 extra rows"),
    ("init rows with reason unsafe", 143, "dump-a excluded-unsafe.counts.tsv: 125 defn + 10 opaque + 8 axiom"),
    ("init rows with reason unsafe-rec", 531, "dump excluded `partial` = probe isUnsafeRecName 531 (excluded-unsafe.counts.tsv)"),
    ("std first rows", 52899, "dump-b: 52,923 distinct Std names, 52,899 not in Init"),
    ("std distinct names", 52923, "dump-b hash-vectors / route 2"),
    ("init extern entries", 695, "gate/extension-census.private.tsv externAttr"),
    ("init implemented-by entries", 103, "gate/extension-census.private.tsv implementedByAttr"),
    ("literal prelude reading: measurable rows", 0, "dump-b: all 1,180 tree files are `prelude` files"),
    # the readings of gatekeeper GK-23 (written to ecp-e0r2-records.PROGRESS.md before the first run; sources:
    # GK-23's text, the corpus result's open point 2, the earlier facts.json)
    ("init measurable rows", 64962, "GK-23: Init 64,962 (grind attribute a status, not a reason)"),
    ("std measurable rows", 52078, "GK-23: Std 52,078"),
    ("measurable rows", 117040, "GK-23: 117,040"),
    ("measurable rows without the grind attribute", 109445, "earlier facts.json measurable_rows 60,956 + 48,489"),
    ("reading per command: modules with a measurable row", 1008, "corpus result open point 2: 1,008 modules"),
    ("reading module level, every reason: modules", 574, "corpus result open point 2: 574 modules"),
    ("reading module level, every reason: rows", 31338, "corpus result open point 2: 31,338 rows"),
    ("reading module level without grind: modules", 715, "corpus result open point 2: 715 modules"),
    ("reading module level without grind: rows", 62007, "corpus result open point 2: 62,007 rows"),
]
READINGS = {"prelude": "operational", "exclusion": "per-command", "grind_attribute": "status column"}


# the Init macro commands both macro lists name (277: the count of the corpus agent's first comparison, run before
# the census classifier was corrected; the correction changes classes, not which commands define macros)
EXPECT_MACRO_COMMANDS = 277


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--gs", required=True)
    ap.add_argument("--literal-gs", help="the lists built with --prelude-reading literal")
    ap.add_argument("--macros-tsv", required=True)
    ap.add_argument("--readings-json", help="module_readings.py --json output (the three readings' counts)")
    a = ap.parse_args()

    def tsv(p):
        with open(p, encoding="utf-8") as fh:
            return list(csv.DictReader(fh, delimiter="\t"))

    mods = tsv(os.path.join(a.gs, "modules.tsv"))
    decls = tsv(os.path.join(a.gs, "declarations.tsv"))
    notes = {(r["corpus"], r["note"]): int(r["count"]) for r in tsv(os.path.join(a.gs, "notes.tsv"))
             if r["count"].lstrip("-").isdigit()}
    excl = {(r["corpus"], r["reason"]): (int(r["rows_by_first_reason"]), int(r["rows_with_reason"]))
            for r in tsv(os.path.join(a.gs, "exclusions.tsv"))}
    got = {}
    for src in ("init", "std"):
        got[f"{src} modules"] = sum(1 for m in mods if m["corpus"] == src)
        got[f"{src} modules with tree"] = sum(1 for m in mods if m["corpus"] == src and m["tree"] == "1")
    rows = collections.defaultdict(list)
    for r in decls:
        rows[r["module"].split(".")[0].lower()].append(r)
    got["init constant rows"] = len(rows["init"])
    got["init first rows (distinct names)"] = sum(1 for r in rows["init"] if r["first"] == "1")
    got["init duplicate-copy rows"] = sum(1 for r in rows["init"] if r["first"] == "0")
    got["init rows with reason unsafe"] = excl[("init", "unsafe")][1]
    got["init rows with reason unsafe-rec"] = excl[("init", "unsafe-rec")][1]
    got["std first rows"] = sum(1 for r in rows["std"] if r["first"] == "1")
    got["std distinct names"] = len({r["name"] for r in rows["std"]} | set())
    got["init extern entries"] = notes[("init", "entries:extern")]
    got["init implemented-by entries"] = notes[("init", "entries:implemented-by")]
    for src in ("init", "std"):
        got[f"{src} measurable rows"] = sum(1 for r in rows[src] if r["measurable"] == "1")
    got["measurable rows"] = sum(1 for r in decls if r["measurable"] == "1")
    got["measurable rows without the grind attribute"] = sum(1 for r in decls if r["measurable"] == "1"
                                                             and r["grind_attribute"] == "0")
    if a.readings_json:
        with open(a.readings_json, encoding="utf-8") as fh:
            rd = json.load(fh)
        got["reading per command: modules with a measurable row"] = rd["per_command"]["modules_with_measurable_rows"]
        got["reading module level, every reason: modules"] = rd["module_level_every_reason"]["modules"]
        got["reading module level, every reason: rows"] = rd["module_level_every_reason"]["rows"]
        got["reading module level without grind: modules"] = rd["module_level_without_grind"]["modules"]
        got["reading module level without grind: rows"] = rd["module_level_without_grind"]["rows"]
    if a.literal_gs:
        lm = tsv(os.path.join(a.literal_gs, "declarations.tsv"))
        got["literal prelude reading: measurable rows"] = sum(1 for r in lm if r["measurable"] == "1")
    else:
        got.pop("literal prelude reading: measurable rows", None)
    bad = 0
    print("G-2 expectations (written before the first run):")
    for what, exp, src in EXPECT:
        if what not in got:
            continue
        ok = got[what] == exp
        bad += not ok
        print(f"  {'PASS' if ok else 'FAIL'}  {what}: expected {exp:,} measured {got[what]:,}   [{src}]")

    # identities that must hold whatever the data
    ident = []
    ident.append(("rows = measurable + rows with a reason",
                  len(decls) == sum(1 for r in decls if r["measurable"] == "1") + sum(1 for r in decls if r["reasons"])))
    ident.append(("rows with reason unsafe/unsafe-rec = excluded rows of the dump (674 for Init)",
                  sum(1 for r in rows["init"] if "unsafe" in r["reasons"].split(",")
                      or "unsafe-rec" in r["reasons"].split(",")) == 674))
    per = collections.Counter(r["module"] for r in decls if r["measurable"] == "1")
    ident.append(("per module: measurable_rows column = measurable rows of declarations.tsv",
                  all(int(m["measurable_rows"]) == per[m["module"]] for m in mods)))
    ident.append(("exclusions.tsv rows_with_reason = rows with that reason in declarations.tsv",
                  all(excl[(src, rs)][1] == sum(1 for r in rows[src] if rs in r["reasons"].split(","))
                      for (src, rs) in excl)))
    ident.append(("rows_by_first_reason sums to the rows with any reason",
                  sum(v[0] for v in excl.values()) == sum(1 for r in decls if r["reasons"])))
    ident.append(("every row is sorted by (module bytes, pos)",
                  all((decls[i]["module"].encode(), int(decls[i]["pos"])) <= (decls[i + 1]["module"].encode(),
                                                                             int(decls[i + 1]["pos"]))
                      for i in range(len(decls) - 1))))
    ident.append(("grind_attribute is a status: a column of 0/1, never among the reasons",
                  all(r["grind_attribute"] in ("0", "1") and "grind-attribute" not in r["reasons"].split(",")
                      for r in decls)))
    ident.append(("measurable = measurable without grind + measurable with grind",
                  sum(1 for r in decls if r["measurable"] == "1") ==
                  sum(1 for r in decls if r["measurable"] == "1" and r["grind_attribute"] == "0") +
                  sum(1 for r in decls if r["measurable"] == "1" and r["grind_attribute"] == "1")))
    with open(os.path.join(a.gs, "facts.json"), encoding="utf-8") as fh:
        facts = json.load(fh)
    ident.append((f"facts.json records the readings {READINGS}", facts.get("readings") == READINGS))
    for what, ok in ident:
        bad += not ok
        print(f"  {'PASS' if ok else 'FAIL'}  identity: {what}")

    # the macro classification against part 1e (macro-sources.tsv): two implementations of one rule (this
    # directory's `macro_is_program` over gs/macro_commands.tsv; macro_census.py `classify_tree` over
    # macro-sources.tsv, written separately), compared exactly on every Init macro command both list.  A command is
    # `program` in 1e when any of its macroAttribute entries is.  No difference is explained away (gatekeeper GK-7).
    mine = {}
    for r in tsv(os.path.join(a.gs, "macro_commands.tsv")):
        if r["module"].startswith("Init"):
            mine[(r["module"], int(r["cmd"]))] = r["class"]
    theirs = collections.defaultdict(set)
    for r in tsv(a.macros_tsv):
        if r["class"] in ("program", "template"):
            theirs[(".".join(json.loads(r["decl_module"])), int(r["cmd"]))].add(r["class"])
    diff = []
    compared = 0
    for k, cl in sorted(mine.items()):
        t = theirs.get(k)
        if t is None:
            continue
        compared += 1
        want = "program" if "program" in t else "template"
        if want != cl:
            diff.append((k, cl, want))
    ok = not diff and compared == EXPECT_MACRO_COMMANDS
    bad += not ok
    print(f"  {'PASS' if ok else 'FAIL'}  macro classification vs part 1e: {compared} Init macro commands compared "
          f"(expected {EXPECT_MACRO_COMMANDS}), {compared - len(diff)} agree, {len(diff)} differ {diff[:5]}")

    # the kind-derived out-of-scope tactics agree with the token reading, except where a command of a D15 syntax
    # module itself (not a use of the tactic) mentions a kind outside a quotation (added after the first run:
    # Std.Tactic.Do.Syntax cmd 46, a `partial def` of the mcases pattern parser)
    dis_i = notes.get(("init", "oos-kind-token-disagree"), 0)
    dis_s = notes.get(("std", "oos-kind-token-disagree"), 0)
    ok = dis_i == 0 and dis_s <= 1
    bad += not ok
    print(f"  {'PASS' if ok else 'FAIL'}  kind/token cross-check of the out-of-scope tactics: disagreeing commands "
          f"init {dis_i} (expected 0), std {dis_s} (expected at most 1, Std.Tactic.Do.Syntax command 46)")

    print("\nG-2 counts (the numbers a later wave pins):")
    for src in ("init", "std"):
        m = [x for x in mods if x["corpus"] == src]
        r = rows[src]
        print(f"  {src}: modules {len(m)} (tree {sum(1 for x in m if x['tree'] == '1')}), "
              f"constant rows {len(r):,}, first rows {sum(1 for x in r if x['first'] == '1'):,}, "
              f"duplicate-copy rows {sum(1 for x in r if x['first'] == '0'):,}, "
              f"measurable rows {sum(1 for x in r if x['measurable'] == '1'):,}, "
              f"measurable distinct {sum(1 for x in r if x['measurable'] == '1' and x['first'] == '1'):,}, "
              f"measurable without the grind attribute "
              f"{sum(1 for x in r if x['measurable'] == '1' and x['grind_attribute'] == '0'):,}, "
              f"grind-attribute status rows {sum(1 for x in r if x['grind_attribute'] == '1'):,}")
        for rs in ("prelude", "unsafe", "unsafe-rec", "extern", "implemented-by", "macro-lean-code",
                   "exec-lean-code", "oos-tactic"):
            print(f"      reason {rs:16s} first-reason {excl[(src, rs)][0]:>7,}   any {excl[(src, rs)][1]:>7,}")
        attr = collections.Counter(x["attribution"].split(":")[0].split("+")[0] for x in r)
        print("      attribution:", dict(sorted(attr.items())))
    print("RESULT", "PASS" if not bad else "FAIL")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
