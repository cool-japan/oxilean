#!/usr/bin/env python3
"""Wave E0 step 4b: a census of Lean's own tests (plan H1) by reading the files.

Usage:
  h1_census.py --tests DIR --out DIR [--sample-trees DIR]

  --tests         <lean source root>/tests  (Lean v4.37.0-rc1, fetched by the orchestrator)
  --out           output directory: files.txt (the H1 list: every .lean below tests/elab, relative to tests/,
                  sorted bytewise), files-elab_fail.txt, census.tsv (one row per .lean file of every test
                  directory), summary.tsv (counts per directory and per criterion), funnel.tsv (the
                  measurable-at-M2 funnel for tests/elab and tests/elab_fail), notes
  --sample-trees  part 1i's h1-sample (<stem>/trees/<stem>.jsonl, goldparse headers): the header reading
                  here is checked against them (a second route that does not read text)

What "by reading" means: comments (nested `/- -/`, `--`) and string literals are removed first, then the
header (`module`, `prelude`, `import` lines) and the constructs are matched as words.  Nothing is parsed
by the real Lean parser.  The census cannot know (listed in summary.tsv under `cannot_know`):
  - whether a `macro`/`macro_rules`/`syntax`... right-hand side is a template or Lean code (D6);
  - whether a `#eval` is wrapped in `#guard_msgs` and what it prints, or is reached at all;
  - which tactics or elaborator features a file needs (so how many measurable files reach a seam);
  - files that only take their meaning from other files of their directory (`*.lean.dir`, project piles);
  - names that come out of `open`/`export`/macro expansion (a hidden `grind`, `native_decide`);
  - whether the expected output (`.out.expected`) matches Lean's messages (that is the recording's job).
"""
import argparse
import csv
import json
import os
import re
import sys

D15_TACTIC = {
    "grind": r"(?<![\w.'])grind(?![\w'])",
    "bv_decide": r"(?<![\w.'])bv_(decide|normalize|check)(?![\w'])",
    "libsearch": r"(?<![\w.'])(exact|apply|rw)\?(?![\w])",
    "mvcgen": r"(?<![\w.'])mvcgen(?![\w'])",
    "native_decide": r"(?<![\w.'])native_decide(?![\w'])|decide\s*\+\s*native|Lean\.ofReduceBool|ofReduceBool",
}
EXEC = {
    "eval": r"(?<![\w.'])#eval!?(?![\w])",
    "run_cmd": r"(?<![\w.'])run_(cmd|elab|meta|tac)(?![\w'])",
    "elab": r"(?<![\w.'])elab(_rules)?(?![\w'!?])",
    "initialize": r"(?<![\w.'])(builtin_)?initialize(?![\w'])",
}
MACRO = {"macro": r"(?<![\w.'])macro(?![\w_'])", "macro_rules": r"(?<![\w.'])macro_rules(?![\w'])"}
OTHER = {
    "unsafe": r"(?<![\w.'])unsafe(?![\w'])",
    "extern": r"(?<![\w.'])extern(?![\w'])",
    "implemented_by": r"(?<![\w.'])implemented_by(?![\w'])",
}
ALL = {}
ALL.update({"d15_" + k: v for k, v in D15_TACTIC.items()})
ALL.update({"exec_" + k: v for k, v in EXEC.items()})
ALL.update({"uses_" + k: v for k, v in MACRO.items()})
ALL.update({"uses_" + k: v for k, v in OTHER.items()})
COMPILED = {k: re.compile(v) for k, v in ALL.items()}


def strip_lean(src):
    """Remove comments and string literals, keeping line structure (everything removed becomes spaces or
    newlines).  Lean lexical rules: `--` to end of line; `/- ... -/` nests; strings with `\\` escapes; raw
    strings r"..." and r#"..."#; a character literal 'x' is not a string (an apostrophe is also an identifier
    character, so it is left alone)."""
    out = []
    i, n = 0, len(src)
    while i < n:
        c = src[i]
        if c == "-" and src.startswith("--", i):
            j = src.find("\n", i)
            if j < 0:
                j = n
            i = j
        elif c == "/" and src.startswith("/-", i):
            depth, j = 1, i + 2
            while j < n and depth > 0:
                if src.startswith("/-", j):
                    depth += 1
                    j += 2
                elif src.startswith("-/", j):
                    depth -= 1
                    j += 2
                else:
                    if src[j] == "\n":
                        out.append("\n")
                    j += 1
            out.append(" ")
            i = j
        elif c == "r" and re.match(r'r#*"', src[i:i + 8]) and (i == 0 or not (src[i - 1].isalnum() or src[i - 1] in "_'.")):
            m = re.match(r'r(#*)"', src[i:i + 8])
            hashes = m.group(1)
            end = '"' + hashes
            j = src.find(end, i + len(m.group(0)))
            j = n if j < 0 else j + len(end)
            out.append(" " + "\n" * src.count("\n", i, j))
            i = j
        elif c == '"':
            j = i + 1
            while j < n and src[j] != '"':
                j += 2 if src[j] == "\\" else 1
            j = min(j + 1, n)
            out.append(" " + "\n" * src.count("\n", i, j))
            i = j
        else:
            out.append(c)
            i += 1
    return "".join(out)


_IMPORT = re.compile(r"\s*(?:(?:public|meta)\s+)*import(?:\s+(?:public|meta|all))*\s+([A-Za-z_«][^\s]*)")


def read_header(stripped):
    """(is_module, has_prelude, [imports]) from the leading part of the stripped text."""
    pos = 0
    n = len(stripped)
    is_module = has_prelude = False

    def skip_ws(p):
        while p < n and stripped[p].isspace():
            p += 1
        return p

    pos = skip_ws(pos)
    if stripped.startswith("module", pos) and not stripped[pos + 6:pos + 7].isalnum():
        is_module = True
        pos = skip_ws(pos + 6)
    if stripped.startswith("prelude", pos) and not stripped[pos + 7:pos + 8].isalnum():
        has_prelude = True
        pos = skip_ws(pos + 7)
    imports = []
    while True:
        m = _IMPORT.match(stripped, pos)
        if not m:
            break
        imports.append(m.group(1))
        pos = skip_ws(m.end())
    return is_module, has_prelude, imports


def classify_imports(imports):
    if not imports:
        return "none"
    tops = {i.split(".")[0] for i in imports}
    if tops <= {"Init"}:
        return "init"
    if "Lean" in tops:
        return "lean"
    if "Std" in tops and tops <= {"Init", "Std"}:
        return "std"
    return "other"


def census_file(path, rel):
    with open(path, "rb") as fh:
        raw = fh.read()
    src = raw.decode("utf-8", errors="replace")
    st = strip_lean(src)
    is_module, has_prelude, imports = read_header(st)
    row = {"file": rel, "bytes": len(raw), "lines": src.count("\n") + (0 if src.endswith("\n") or not src else 1),
           "module": int(is_module), "prelude": int(has_prelude), "imports": " ".join(imports) if imports else "",
           "imports_class": classify_imports(imports),
           "expected_output": int(os.path.exists(path + ".out.expected")),
           "no_test": int(os.path.exists(path + ".no_test"))}
    for k, rx in COMPILED.items():
        row[k] = len(rx.findall(st))
    return row


def measurable(row, lenient):
    """Measurable at M2 by reading: a non-module, non-prelude file whose imports are Init only (or nothing)
    and that contains none of the D15 constructs.  `lenient` also allows macro/macro_rules (template macros
    are data, D6)."""
    if row["module"] or row["prelude"] or row["imports_class"] not in ("none", "init"):
        return False
    if row["no_test"]:
        return False
    keys = [k for k in ALL if k.startswith(("d15_", "exec_"))] + ["uses_unsafe", "uses_extern", "uses_implemented_by"]
    if not lenient:
        keys += ["uses_macro", "uses_macro_rules"]
    return not any(row[k] for k in keys)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--tests", required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--sample-trees")
    a = ap.parse_args()
    os.makedirs(a.out, exist_ok=True)

    rows = []
    for top in sorted(os.listdir(a.tests)):
        base = os.path.join(a.tests, top)
        if not os.path.isdir(base):
            continue
        for dp, dns, fns in os.walk(base):
            dns.sort()
            for fn in sorted(fns):
                if fn.endswith(".lean"):
                    p = os.path.join(dp, fn)
                    rel = os.path.relpath(p, a.tests).replace(os.sep, "/")
                    r = census_file(p, rel)
                    r["dir"] = top
                    rows.append(r)
    rows.sort(key=lambda r: r["file"].encode("utf-8"))
    cols = ["file", "dir", "bytes", "lines", "module", "prelude", "imports_class", "imports", "expected_output",
            "no_test"] + list(ALL)
    with open(os.path.join(a.out, "census.tsv"), "w", encoding="utf-8", newline="\n") as fh:
        fh.write("\t".join(cols) + "\n")
        for r in rows:
            fh.write("\t".join(str(r[c]) for c in cols) + "\n")
    elab = [r for r in rows if r["dir"] == "elab"]
    fail = [r for r in rows if r["dir"] == "elab_fail"]
    with open(os.path.join(a.out, "files.txt"), "w", encoding="utf-8", newline="\n") as fh:
        fh.writelines(r["file"] + "\n" for r in elab)
    with open(os.path.join(a.out, "files-elab_fail.txt"), "w", encoding="utf-8", newline="\n") as fh:
        fh.writelines(r["file"] + "\n" for r in fail)

    summary = []

    def add(scope, what, n):
        summary.append((scope, what, n))

    for scope, rs in [("all", rows)] + [(d, [r for r in rows if r["dir"] == d]) for d in
                                         sorted({r["dir"] for r in rows})]:
        add(scope, "files", len(rs))
        add(scope, "module_files", sum(r["module"] for r in rs))
        add(scope, "prelude_files", sum(r["prelude"] for r in rs))
        for cl in ("none", "init", "lean", "std", "other"):
            add(scope, "imports_" + cl, sum(1 for r in rs if r["imports_class"] == cl))
        for k in ALL:
            add(scope, "files_with_" + k, sum(1 for r in rs if r[k]))
        add(scope, "no_test_files", sum(r["no_test"] for r in rs))
        add(scope, "with_expected_output", sum(r["expected_output"] for r in rs))
        add(scope, "measurable_at_M2_strict", sum(1 for r in rs if measurable(r, False)))
        add(scope, "measurable_at_M2_lenient", sum(1 for r in rs if measurable(r, True)))
    for t in ("a template/program split of macros", "#eval inside #guard_msgs", "seam-reaching files",
              "multi-file piles", "names through open/export/macros", "recorded-output agreement"):
        add("cannot_know", t, "")
    with open(os.path.join(a.out, "summary.tsv"), "w", encoding="utf-8", newline="\n") as fh:
        fh.write("scope\twhat\tcount\n")
        for s in summary:
            fh.write("\t".join(str(x) for x in s) + "\n")

    # the funnel for tests/elab and tests/elab_fail: each line keeps the files that pass all earlier ones
    with open(os.path.join(a.out, "funnel.tsv"), "w", encoding="utf-8", newline="\n") as fh:
        fh.write("scope\tstep\tfiles\n")
        for scope, rs in (("elab", elab), ("elab_fail", fail)):
            steps = [("all .lean files", lambda r: True),
                     ("not a `module` file", lambda r: not r["module"]),
                     ("no `prelude`", lambda r: not r["prelude"]),
                     ("imports nothing or only Init.*", lambda r: r["imports_class"] in ("none", "init")),
                     ("no #eval / run_cmd / elab / initialize (D15 execution)",
                      lambda r: not any(r[k] for k in ALL if k.startswith("exec_"))),
                     ("no grind / bv_decide / exact? / mvcgen / native_decide (D15 modules)",
                      lambda r: not any(r[k] for k in ALL if k.startswith("d15_"))),
                     ("no unsafe / extern / implemented_by (D14)",
                      lambda r: not (r["uses_unsafe"] or r["uses_extern"] or r["uses_implemented_by"])),
                     ("measurable at M2, lenient (macros allowed)", lambda r: True),
                     ("measurable at M2, strict (no macro / macro_rules)",
                      lambda r: not (r["uses_macro"] or r["uses_macro_rules"]))]
            cur = rs
            for name, f in steps:
                cur = [r for r in cur if f(r)]
                fh.write(f"{scope}\t{name}\t{len(cur)}\n")

    # second route: goldparse headers of part 1i's sample
    problems = []
    checked = 0
    if a.sample_trees:
        by_rel = {r["file"]: r for r in rows}
        for stem in sorted(os.listdir(a.sample_trees)):
            tp = os.path.join(a.sample_trees, stem, "trees", stem + ".jsonl")
            if not os.path.exists(tp):
                continue
            with open(tp, encoding="utf-8") as fh:
                hdr = json.loads(fh.readline())
            r = by_rel.get("elab/" + stem + ".lean")
            if r is None or hdr.get("type") != "header":
                problems.append((stem, "no census row or no header"))
                continue
            checked += 1
            gold_imports = " ".join(i["module"] for i in hdr["imports"])
            gold_prelude = int("Lean.Parser.Module.prelude" in hdr["header_tree"])
            gold_module = int(bool(hdr["is_module"]))
            if (gold_imports, gold_prelude, gold_module) != (r["imports"], r["prelude"], r["module"]):
                problems.append((stem, f"gold imports={gold_imports!r} prelude={gold_prelude} module={gold_module}"
                                       f" census imports={r['imports']!r} prelude={r['prelude']} module={r['module']}"))
    with open(os.path.join(a.out, "header-check.txt"), "w", encoding="utf-8", newline="\n") as fh:
        fh.write(f"checked {checked} sample files against goldparse headers; problems {len(problems)}\n")
        for p in problems:
            fh.write("  " + "\t".join(p) + "\n")
    print(f"files={len(rows)} elab={len(elab)} elab_fail={len(fail)} header-check: {checked} checked, "
          f"{len(problems)} problems")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
