#!/usr/bin/env python3
"""The macro census against a second route through real Lean: `trace.Elab.step` (gatekeeper GK-7).

Adopted from the verifier's `r11.py` (ecp-e0-v-real-work/py/r11.py) as a permanent check, with three
changes: the trace comes from one plain `lean --json` run per file with the options on the command
line (`run_macro_trace.sh`; no `set_option … in` is inserted, so command texts, positions and
hygiene stay the file's own), each trace message is given to the command whose source range holds
its position, and the syntax kinds that are macros are read from Lean's own table
(`trace/MacroKinds.lean`: every key of `macroAttribute`, builtins and scoped entries included), not
from the census under test.

Usage: macro_trace_check.py --traces DIR --commands-tsv FILE --file-out DIR --src DIR
                            [--expect-commands N] [--report FILE] [STEM...]

  --traces        run_macro_trace.sh's output (<stem>.trace.jsonl, macro-kinds.txt)
  --commands-tsv  the census's commands.tsv (macro_census.py)
  --file-out      the async-false `librarydump file` recordings (command source ranges)
  --src           the directory of the yardstick files (<stem>.lean): trace positions are line and
                  column, converted to the recordings' byte offsets from these bytes (the trace's
                  own `fileName` is a location of the machine that ran it and is not read)
  --expect-commands  the number of yardstick commands that must be checked (default 97)
  STEM...         the yardstick files (default: every <stem>.trace.jsonl of --traces)

How an expansion is read from the trace (`Lean/Elab/Term/TermElabM.lean:1946`, `elabTermAux`;
`Lean/Elab/Tactic/Basic.lean:215`, `evalTactic`): a traced step whose first child step is of the same
sort (term with the same expected type, or tactic) and shows different syntax; the step's syntax kind
(the head of its raw syntax, `Syntax.formatStx`: `Lean.Parser.` dropped, `«»` escapes) must be a key
of `macroAttribute`, otherwise the child is nested evaluation (a tactic sequence, parentheses, an
application) and not an expansion. A trace keeps the steps of failed and backtracked alternatives
(`Term.SavedState.restore` keeps the trace state), so these are seen here as well.

The check: for every yardstick command, every macro kind that the trace shows expanding is among the
kinds commands.tsv lists for that command (its info-tree expansions, its expansions that Lean undid,
its declined calls). The trace does not see command macros and probe expansions, so the converse is
not required; counts per kind are printed for information. Exit 0 when nothing is missing and the
expected number of commands was checked; 1 otherwise; 2 on usage errors.
"""
import argparse
import collections
import json
import os
import re
import sys

STEP = re.compile(r"^(\s*)\[Elab\.step\] (?:\S+ )?(.*)$")
CLASS_SPLIT = re.compile(r"=(?:template|program|builtin|elaborator|\?|):")


def split_name_text(text):
    """Components of a printed name: `.` separates, `«…»` escapes a component."""
    comps, cur, i = [], "", 0
    while i < len(text):
        c = text[i]
        if c == "«":
            j = text.index("»", i)
            cur += text[i + 1:j]
            i = j + 1
        elif c == ".":
            comps.append(cur)
            cur = ""
            i += 1
        else:
            cur += c
            i += 1
    comps.append(cur)
    return tuple(comps)


def strip_parser(comps):
    """`Name.replacePrefix Lean.Parser anonymous`, what `Syntax.formatStx` prints."""
    return comps[2:] if comps[:2] == ("Lean", "Parser") else comps


def head_kind(stx):
    """The syntax kind of a raw-printed syntax: the head of a node, or None for an identifier or atom."""
    stx = stx.strip()
    if not stx.startswith("("):
        return None
    i, n = 1, len(stx)
    out = ""
    while i < n and stx[i] not in " \n()[]":
        if stx[i] == "«":
            j = stx.index("»", i)
            out += stx[i:j + 1]
            i = j + 1
        else:
            out += stx[i]
            i += 1
    return strip_parser(split_name_text(out))


def parse_steps(text):
    """(depth, sort, expected type, syntax text) of every Elab.step line of one trace message."""
    lines = text.split("\n")
    steps = []
    i = 0
    while i < len(lines):
        m = STEP.match(lines[i])
        if not m:
            i += 1
            continue
        depth, rest = len(m.group(1)), m.group(2)
        if rest.startswith("expected type:"):
            exp = rest[len("expected type:"):].rsplit(", term", 1)[0].strip()
            sort, body = "term", []
        else:
            exp, sort, body = None, "tactic", [rest]
        j = i + 1
        while j < len(lines) and lines[j].strip() and not lines[j].lstrip().startswith("[") and \
                (len(lines[j]) - len(lines[j].lstrip())) > depth:
            body.append(lines[j].strip())
            j += 1
        steps.append((depth, sort, exp, " ".join(body)))
        i = j
    return steps


def expansions(steps, macro_kinds):
    out = []
    for k, (d, sort, exp, stx) in enumerate(steps):
        for c in steps[k + 1:]:
            if c[0] <= d:
                break
            if c[1] == sort and c[2] == exp and c[3] != stx:
                hk = head_kind(stx)
                if hk is not None and hk in macro_kinds:
                    out.append(hk)
            break
    return out


def byte_offsets(src_path):
    with open(src_path, "rb") as fh:
        data = fh.read()
    starts, off = [], 0
    for ln in data.split(b"\n"):
        starts.append((off, ln))
        off += len(ln) + 1
    return starts


def to_byte(starts, line, col):
    off, ln = starts[line - 1]
    return off + len(ln.decode("utf-8")[:col].encode("utf-8"))


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--traces", required=True)
    ap.add_argument("--commands-tsv", required=True)
    ap.add_argument("--file-out", required=True)
    ap.add_argument("--src", required=True)
    ap.add_argument("--expect-commands", type=int, default=97)
    ap.add_argument("--report")
    ap.add_argument("stems", nargs="*")
    a = ap.parse_args()
    with open(os.path.join(a.traces, "macro-kinds.txt"), encoding="utf-8") as fh:
        macro_kinds = {strip_parser(tuple(str(c) for c in json.loads(l))) for l in fh if l.strip()}
    census = collections.defaultdict(collections.Counter)
    with open(a.commands_tsv, encoding="utf-8") as fh:
        head = fh.readline().rstrip("\n").split("\t")
        for line in fh:
            r = dict(zip(head, line.rstrip("\n").split("\t")))
            for col in ("attributed", "uncommitted", "declined"):
                for item in (r.get(col) or "").split(" | "):
                    if item.strip():
                        kind = CLASS_SPLIT.split(item)[0]
                        census[(r["file"], int(r["cmd"]))][strip_parser(tuple(kind.split(".")))] += 1
    stems = a.stems or sorted(f[:-len(".trace.jsonl")] for f in os.listdir(a.traces) if f.endswith(".trace.jsonl"))
    out = []
    checked = missing_total = exp_total = 0
    unplaced = 0
    for stem in stems:
        with open(os.path.join(a.file_out, stem + ".commands.jsonl"), encoding="utf-8") as fh:
            recs = [json.loads(l) for l in fh if l.strip()]
        cmds = [r for r in recs if r["rec"] == "command" and r.get("range")]
        src = byte_offsets(os.path.join(a.src, stem + ".lean"))
        traced = collections.defaultdict(collections.Counter)
        with open(os.path.join(a.traces, stem + ".trace.jsonl"), encoding="utf-8") as fh:
            for line in fh:
                m = json.loads(line)
                if "[Elab.step]" not in m.get("data", ""):
                    continue
                b = to_byte(src, m["pos"]["line"], m["pos"]["column"])
                owner = [c["cmd"] for c in cmds if c["range"][0] <= b <= c["range"][1]]
                if not owner:
                    unplaced += 1
                    continue
                for k in expansions(parse_steps(m["data"]), macro_kinds):
                    traced[owner[0]][k] += 1
        for c in cmds:
            if json.loads(c["kind"]) == ["Lean", "Parser", "Command", "eoi"]:
                continue
            checked += 1
            have = census.get((stem, c["cmd"]), collections.Counter())
            miss = sorted(k for k in traced[c["cmd"]] if k not in have)
            exp_total += sum(traced[c["cmd"]].values())
            missing_total += len(miss)
            kinds = sorted(set(traced[c["cmd"]]) | set(have))
            for k in kinds:
                flag = "MISSING" if k in miss else ("" if traced[c["cmd"]][k] == have[k] else "count")
                out.append(f"{stem}#{c['cmd']}\t{'.'.join(k)}\ttrace {traced[c['cmd']][k]}\tcensus {have[k]}\t{flag}")
    ok = missing_total == 0 and checked == a.expect_commands and unplaced == 0
    lines = out + [f"commands checked {checked} (expected {a.expect_commands}); traced expansions {exp_total}; "
                   f"trace kinds missing from commands.tsv {missing_total}; trace messages outside every command {unplaced}",
                   "MACRO-TRACE: " + ("PASS" if ok else "FAIL")]
    text = "\n".join(lines) + "\n"
    if a.report:
        with open(a.report, "w", encoding="utf-8") as fh:
            fh.write(text)
    sys.stdout.write("\n".join([l for l in out if l.endswith("MISSING")][:40] + lines[-2:]) + "\n")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
