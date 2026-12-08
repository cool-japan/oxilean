#!/usr/bin/env python3
"""Wave E0 part 1i: the per-file table of the H1 cost sample (run_h1.sh output).

Usage: h1_summary.py OUT      (writes OUT/summary.tsv and prints it with totals)

Per file: wall seconds, peak RSS and output bytes of both tools; the number of commands
(`librarydump file`: command snapshots without `eoi`; goldparse: header stats.commands); the
error messages Lean reports (`file` messages of severity error, header messages included) and
goldparse's elaboration-error and parse-error command counts; the imports (goldparse header) and
whether any import is outside `Init` (a module whose root is not `Init`; `Init` itself counts as
Init).
"""
import gzip
import json
import os
import sys


def load(path):
    if not os.path.exists(path):
        return []
    op = gzip.open if path.endswith(".gz") else open
    with op(path, "rt", encoding="utf-8") as fh:
        return [json.loads(l) for l in fh if l.strip()]


def main():
    out = sys.argv[1]
    runs = {}
    with open(os.path.join(out, "runs.tsv"), encoding="utf-8") as fh:
        next(fh)
        for line in fh:
            stem, tool, rc, secs, rss, size = line.rstrip("\n").split("\t")
            runs.setdefault(stem, {})[tool] = (int(rc), int(secs), rss, size)
    head = ["stem", "file_exit", "file_s", "file_rss", "file_bytes", "gold_exit", "gold_s", "gold_rss",
            "gold_bytes", "commands_file", "commands_gold", "lean_errors", "gold_elab_error_cmds",
            "gold_parse_error_cmds", "imports", "beyond_init"]
    rows = [head]
    tot = {"file_s": 0, "gold_s": 0, "file_bytes": 0, "gold_bytes": 0}
    for stem in sorted(runs):
        r = runs[stem]
        f = r.get("file", (None, 0, "?", "0"))
        g = r.get("goldparse", (None, 0, "?", "0"))
        cmds = load(os.path.join(out, stem, "file", stem + ".commands.jsonl"))
        ncmd = sum(1 for c in cmds if c.get("rec") == "command" and json.loads(c["kind"]) != ["Lean", "Parser", "Command", "eoi"])
        errs = sum(1 for c in cmds if c.get("rec") == "command" for m in c["messages"] if m["severity"] == "error")
        errs += sum(1 for c in cmds if c.get("rec") == "summary" for m in c["headerMessages"] if m["severity"] == "error")
        gold = load(os.path.join(out, stem, "trees", stem + ".jsonl"))
        hdr = gold[0] if gold else {}
        st = hdr.get("stats", {})
        imports = [i.get("module") for i in hdr.get("imports", [])]
        beyond = any(str(m).split(".")[0] != "Init" for m in imports)
        rows.append([stem, str(f[0]), str(f[1]), f[2], f[3], str(g[0]), str(g[1]), g[2], g[3],
                     str(ncmd) if cmds else "-", str(st.get("commands", "-")), str(errs) if cmds else "-",
                     str(st.get("elab_error_commands", "-")), str(st.get("parse_error_commands", "-")),
                     " ".join(str(m) for m in imports) or "(none: Init implicit)", "yes" if beyond else "no"])
        tot["file_s"] += f[1]
        tot["gold_s"] += g[1]
        tot["file_bytes"] += int(f[3] or 0)
        tot["gold_bytes"] += int(g[3] or 0)
    text = "\n".join("\t".join(r) for r in rows) + "\n"
    text += "totals\t" + "\t".join(f"{k}={v}" for k, v in tot.items()) + f"\tfiles={len(runs)}\n"
    with open(os.path.join(out, "summary.tsv"), "w", encoding="utf-8") as fh:
        fh.write(text)
    sys.stdout.write(text)


if __name__ == "__main__":
    main()
