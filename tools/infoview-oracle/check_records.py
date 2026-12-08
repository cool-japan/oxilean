#!/usr/bin/env python3
"""Gate over the infoview oracle records: `<name>.steps.jsonl` and `<name>.terms.jsonl` against
`<name>.lean` and MANIFEST.tsv.

Usage:
    check_records.py [--dir DIR]                 run every check; exit 1 and list each failure
    check_records.py --self-test [--dir DIR]     plant faults into temporary copies; each must be
                                                 caught by the check named for it (exit 1 if not)

DIR defaults to crates/oxilean-elab/tests/fixtures/steps of this repository (found relative to
this script). Nothing here runs Lean: the checks recompute what can be recomputed from the source
bytes and cross-check the records with each other. Named checks:

  pairing    every fixture has its records (steps and terms) and a manifest row, and the other way round
  file       the `file` record (format, name, byte and line counts)
  order      record kinds in the documented order: file, decl/cmd, step, tactic, msg, summary
  summary    the summary's counts equal the records; holes, ambiguous and unmatched results are 0
  decls      command indices dense; ranges (byte -> line / UTF-16 column) and selection text
  steps      ids, parent, path and depth; ranges and text; goal counts and hypothesis lists;
             cursor intervals obey the server's rule (before: from the start; after: strictly after
             the start; up to the end of the trailing whitespace, at least one character, or EOF)
  tactics    ids, nesting by containment, ranges and text; runs link to steps of the same kind and
             range; ran = runs not empty
  messages   ranges; `step` is the innermost canonical step containing the start, `tactic` the
             innermost written tactic; error flags of steps and tactics agree with the messages
  multi      multi_result_positions equals the positions covered by two or more steps' intervals
  manifest   message counts, `severity:line` of every message, not-run tactics and multi positions
             equal MANIFEST.tsv
  coverage   every topic the oracle must cover appears somewhere (tactics, structure, non-ASCII with
             an astral character before a tactic, failures, unsolved goals, sorry, do, outline)
  terms      `<name>.terms.jsonl`: file record, order (file, binder, scope, ref, summary), ranges
             (byte -> line / UTF-16 column), a local binder's or reference's name is the source text of
             its range (inaccessible `✝` names excepted), binders and scopes sorted and without
             duplicates, `cmd` / `decl` are the command holding the start (from the step records),
             `in_tactic` = inside a written tactic, a pattern variable is a local binder outside
             tactics or inside a destructuring tactic `have` / `let` (`have ⟨hp, _⟩ := h` expands to a
             term-level match, so Lean marks its names as pattern variables), every reference's definition (when it has one: a local made by `specialize` or
             an anonymous `have` has none) is a binder of its kind, summary counts
  readme     the fixture directory's README.md says what the records say: one table row per fixture
             with its declarations, written tactics ran / all, tactic nodes / shown, the tactics used
             (in order of first appearance) and errors / warnings; the totals sentence, the number of
             cursor positions of the server cross-check (character starts, the line feed of a CRLF
             pair excepted), and the term records' totals
"""
import argparse
import bisect
import json
import os
import re
import shutil
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.normpath(os.path.join(HERE, "..", ".."))
DEFAULT_DIR = os.path.join(REPO, "crates", "oxilean-elab", "tests", "fixtures", "steps")
FORMAT = 1
TERMS_FORMAT = 1
TERMS_ORDER = {"file": 0, "binder": 1, "scope": 2, "ref": 3, "summary": 4}
ORDER = {"file": 0, "decl": 1, "cmd": 1, "step": 2, "tactic": 3, "msg": 4, "summary": 5}

REQUIRED_TACTICS = {
    "intro": "Lean.Parser.Tactic.intro",
    "intros": "Lean.Parser.Tactic.intros",
    "exact": "Lean.Parser.Tactic.exact",
    "apply": "Lean.Parser.Tactic.apply",
    "refine": "Lean.Parser.Tactic.refine",
    "constructor": "Lean.Parser.Tactic.constructor",
    "cases": "Lean.Parser.Tactic.cases",
    "rcases": "Lean.Parser.Tactic.rcases",
    "obtain": "Lean.Parser.Tactic.obtain",
    "induction": "Lean.Parser.Tactic.induction",
    "rfl": "Lean.Parser.Tactic.tacticRfl",
    "simp": "Lean.Parser.Tactic.simp",
    "omega": "Lean.Parser.Tactic.omega",
    "rw": "Lean.Parser.Tactic.rwSeq",
    "have": "Lean.Parser.Tactic.tacticHave__",
    "show": "Lean.Parser.Tactic.show",
    "specialize": "Lean.Parser.Tactic.specialize",
    "exists": "Lean.Parser.Tactic.«tacticExists_,,»",
    "left": "Lean.Parser.Tactic.left",
    "right": "Lean.Parser.Tactic.right",
    "contradiction": "Lean.Parser.Tactic.contradiction",
    "exfalso": "Lean.Parser.Tactic.tacticExfalso",
    "decide": "Lean.Parser.Tactic.decide",
    "<;>": "Lean.Parser.Tactic.«tactic_<;>_»",
    "·": "Lean.cdot",
    "case": "Lean.Parser.Tactic.case",
    "next": "Lean.Parser.Tactic.«tacticNext_=>_»",
    "first": "Lean.Parser.Tactic.first",
    "try": "Lean.Parser.Tactic.tacticTry_",
    "repeat": "Lean.Parser.Tactic.tacticRepeat_",
    "all_goals": "Lean.Parser.Tactic.allGoals",
    "any_goals": "Lean.Parser.Tactic.anyGoals",
    "calc (tactic)": "Lean.calcTactic",
    "sorry (tactic)": "Lean.Parser.Tactic.tacticSorry",
}
# Written tactics whose pattern (`have ⟨hp, _⟩ := h`, `let ⟨a, b⟩ := p`) Lean elaborates as a term-level
# match: the names it binds are pattern variables although they lie inside a tactic (gk04 s16, gk12 m16).
# Only the kind observed in the records is listed.
PATTERN_TACTIC_KINDS = {"Lean.Parser.Tactic.tacticHave__", "Lean.Parser.Tactic.match"}
ANONYMOUS = "[anonymous]"
DECL_KEYWORDS = ("def", "theorem", "abbrev", "instance", "structure", "inductive", "example", "opaque", "axiom")
REQUIRED_DECL_KINDS = ["theorem", "definition", "structure", "inductive", "instance", "abbrev", "example"]
REQUIRED_CHARS = "αβ₁∀∃→↔∧∨¬≠≤⟨⟩"
REQUIRED_DO_WORDS = ["let mut", "for ", "if ", "return", "try", "catch", "StateM", "ReaderT", "StateT", "IO"]


class Source:
    """A fixture's bytes with line starts, for byte -> (line, UTF-16 column, code-point column)."""

    def __init__(self, data):
        self.data = data
        self.starts = [0] + [i + 1 for i, b in enumerate(data) if b == 0x0A]
        self.char_starts = [i for i, b in enumerate(data) if b & 0xC0 != 0x80] + [len(data)]

    def pos(self, b):
        """(line, UTF-16 column, code-point column), or None when b is not a character start."""
        if b < 0 or b > len(self.data):
            return None
        if b < len(self.data) and self.data[b] & 0xC0 == 0x80:
            return None
        line = bisect.bisect_right(self.starts, b) - 1
        seg = self.data[self.starts[line]:b].decode("utf-8")
        return line, len(seg.encode("utf-16-le")) // 2, len(seg)

    def text(self, s, e):
        return self.data[s:e].decode("utf-8")

    def cursor_positions(self):
        """Character starts a cursor can be at (server_crosscheck.py): all but the line feed of a CRLF."""
        d = self.data
        return [b for b in self.char_starts if not (0 < b < len(d) and d[b] == 0x0A and d[b - 1] == 0x0D)]

    def lean_text(self, s, e):
        """The slice as Lean reads it: the frontend works on `crlfToLf` of the file (v14_crlf_bom)."""
        return self.text(s, e).replace("\r\n", "\n")


class Checker:
    def __init__(self):
        self.failures = []

    def fail(self, check, where, what):
        self.failures.append((check, where, what))

    def range_ok(self, check, where, src, rng):
        """Byte range within the file, and its line / UTF-16 columns equal the recomputed ones."""
        if not isinstance(rng, dict):
            self.fail(check, where, "no range")
            return False
        s, e = rng["byte"]
        if not (0 <= s <= e <= len(src.data)):
            self.fail(check, where, f"byte range {s}-{e} outside the file")
            return False
        ok = True
        for key, b in (("start", s), ("end", e)):
            p = src.pos(b)
            if p is None:
                self.fail(check, where, f"{key} byte {b} is not a character start")
                ok = False
                continue
            want = {"line": p[0], "character": p[1]}
            if rng[key] != want:
                self.fail(check, where, f"{key} {rng[key]} but byte {b} is {want}")
                ok = False
        return ok



def unescaped(part):
    """A name component without the guillemets `«…»` around it (Lean's `escapePart`)."""
    if part.startswith("\u00ab") and part.endswith("\u00bb"):
        return part[1:-1]
    return part

def load(path):
    with open(path, encoding="utf-8") as f:
        return [json.loads(line) for line in f if line.strip()]


def read_manifest(path):
    rows = {}
    with open(path, encoding="utf-8") as f:
        header = None
        for line in f:
            line = line.rstrip("\n")
            if not line or line.startswith("#"):
                continue
            cells = line.split("\t")
            if header is None:
                header = cells
                continue
            rows[cells[0]] = dict(zip(header, cells))
    return rows


def contains(rng, b):
    s, e = rng["byte"]
    return s <= b < e or (s == e == b)


def check_file(ck, name, src, recs, manifest_row):
    where = name
    # order and file record
    if not recs or recs[0].get("rec") != "file":
        ck.fail("file", where, "first record is not `file`")
        return None
    f = recs[0]
    want_file = {"format": FORMAT, "file": name, "bytes": len(src.data), "lines": src.data.count(b"\n") + 1}
    for k, v in want_file.items():
        if f.get(k) != v:
            ck.fail("file", where, f"file.{k} = {f.get(k)!r}, expected {v!r}")
    last = -1
    for i, r in enumerate(recs):
        o = ORDER.get(r.get("rec"))
        if o is None:
            ck.fail("order", where, f"record {i}: unknown kind {r.get('rec')!r}")
            continue
        if o < last:
            ck.fail("order", where, f"record {i}: `{r['rec']}` after a later kind")
        last = o
    if recs[-1].get("rec") != "summary":
        ck.fail("order", where, "last record is not `summary`")
        return None
    summ = recs[-1]
    decls = [r for r in recs if r["rec"] == "decl"]
    cmds = [r for r in recs if r["rec"] in ("decl", "cmd")]
    steps = [r for r in recs if r["rec"] == "step"]
    tacs = [r for r in recs if r["rec"] == "tactic"]
    msgs = [r for r in recs if r["rec"] == "msg"]
    # summary
    sev = lambda s: sum(1 for m in msgs if m["severity"] == s)
    want = {
        "commands": len(cmds), "decls": len(decls), "steps": len(steps),
        "canonical_steps": sum(1 for s in steps if s["canonical"]),
        "shown_steps": sum(1 for s in steps if s["shown"]),
        "tactics": len(tacs), "tactics_ran": sum(1 for t in tacs if t["ran"]),
        "tactics_not_run": sum(1 for t in tacs if not t["ran"]),
        "errors": sev("error"), "warnings": sev("warning"), "infos": sev("information"),
        "holes": 0, "ambiguous_matches": 0, "unmatched_results": 0, "trees": len(cmds),
    }
    for k, v in want.items():
        if summ.get(k) != v:
            ck.fail("summary", where, f"summary.{k} = {summ.get(k)!r}, records give {v!r}")
    # decls and commands
    for i, c in enumerate(sorted(cmds, key=lambda r: r["cmd"])):
        if c["cmd"] != i:
            ck.fail("decls", where, f"command indices not dense at {i} (found {c['cmd']})")
            break
    for d in cmds:
        w = f"{where} cmd {d['cmd']}"
        ck.range_ok("decls", w, src, d["range"])
        if d["rec"] == "decl" and d.get("selection"):
            if ck.range_ok("decls", w + " selection", src, d["selection"]):
                s, e = d["selection"]["byte"]
                sel = src.text(s, e)
                # Lean's `Name.toString` escapes no keyword (`«def»` is the name `def`).
                if d["name"] is not None and not unescaped(d["name"].split(".")[-1]) == unescaped(sel.split(".")[-1]):
                    ck.fail("decls", w, f"selection text {sel!r} does not end the name {d['name']!r}")
    # `[anonymous]`: a declaration whose identifier did not parse (`def 名前` in v13: CJK letters are
    # no identifier characters in Lean); Lean declares nothing under that name
    # A name declared again (`r3e_duplicate_name`: Lean's "`a` has already been declared") is
    # recorded twice; the later declaration declares nothing (no `elab_names`), so a name occurs
    # twice only when every occurrence after the first declares nothing.
    seen = set()
    for d in sorted(decls, key=lambda r: r["cmd"]):
        n = d["name"]
        if n is None or n == ANONYMOUS:
            continue
        if n in seen and d.get("elab_names"):
            ck.fail("decls", where, f"a declaration name occurs twice: {n} (both declare it)")
        seen.add(n)
    # steps
    by_id = {}
    for i, s in enumerate(steps):
        w = f"{where} step {s.get('id')}"
        if s["id"] != i:
            ck.fail("steps", w, f"ids not dense: position {i}")
            continue
        by_id[i] = s
        if s["parent"] is None:
            if len(s["path"]) != 1 or s["depth"] != 0:
                ck.fail("steps", w, "root step with a path longer than one or depth > 0")
        else:
            p = by_id.get(s["parent"])
            if p is None:
                ck.fail("steps", w, "parent is not an earlier step")
            elif s["path"][:-1] != p["path"] or s["cmd"] != p["cmd"]:
                ck.fail("steps", w, "path does not extend the parent's path")
        if s["depth"] != len(s["path"]) - 1:
            ck.fail("steps", w, "depth != len(path) - 1")
        sib = [t for t in steps[:i] if t["parent"] == s["parent"] and t["cmd"] == s["cmd"]]
        if s["path"][-1] != len(sib):
            ck.fail("steps", w, f"sibling index {s['path'][-1]} but {len(sib)} earlier siblings")
        if s["canonical"]:
            if ck.range_ok("steps", w, src, s["range"]):
                a, b = s["range"]["byte"]
                if src.lean_text(a, b) != s["text"]:
                    ck.fail("steps", w, "text differs from the source slice")
        elif s["range"] is not None:
            ck.fail("steps", w, "non-canonical step with a range")
        for key, nkey in (("goals_before", "n_before"), ("goals_after", "n_after")):
            gs = s[key]
            if not isinstance(gs, list):
                ck.fail("steps", w, f"{key} could not be printed: {gs}")
                continue
            if len(gs) != s[nkey]:
                ck.fail("steps", w, f"{nkey} = {s[nkey]} but {len(gs)} goals")
            for g in gs:
                flat = [n for h in g["hyps"] for n in h["names"]]
                if flat != g["hyp_names"]:
                    ck.fail("steps", w, f"hyp_names {g['hyp_names']} != names of hyps {flat}")
        if s["shown"] != bool(s["cursor_before"] or s["cursor_after"]):
            ck.fail("steps", w, "shown disagrees with the cursor intervals")
        if (s["cursor_before"] or s["cursor_after"]) and not s["canonical"]:
            ck.fail("steps", w, "cursor intervals on a non-canonical step")
        if s["canonical"]:
            a, b = s["range"]["byte"]
            trail = s["trail_end"]
            at_eof = trail == len(src.data)
            hi = len(src.data) + 1 if at_eof else max(trail, b + 1)
            for key, lo in (("cursor_before", a), ("cursor_after", a + 1)):
                prev = -1
                for iv in s[key]:
                    x, y = iv
                    if x < prev or (y <= x and not (x == y == len(src.data))):
                        ck.fail("steps", w, f"{key} interval {iv} empty, unsorted or overlapping")
                    # [x, y) holds the character starts from x up to (not including) y; y is the end
                    # of the last included character, so the rule bounds that last start, not y
                    k = bisect.bisect_left(src.char_starts, y) - 1
                    last = x if x == y else src.char_starts[max(k, 0)]
                    if x < lo or last >= hi:
                        ck.fail("steps", w, f"{key} interval {iv} outside the server's rule [{lo}, {hi})")
                    prev = y
    # tactics
    t_by_id = {}
    for i, t in enumerate(tacs):
        w = f"{where} tactic {t.get('id')}"
        if t["id"] != i:
            ck.fail("tactics", w, f"ids not dense: position {i}")
            continue
        t_by_id[i] = t
        if t["parent"] is None:
            if len(t["path"]) != 1 or t["depth"] != 0:
                ck.fail("tactics", w, "root tactic with a path longer than one or depth > 0")
        else:
            p = t_by_id.get(t["parent"])
            if p is None:
                ck.fail("tactics", w, "parent is not an earlier tactic")
            else:
                if t["path"][:-1] != p["path"] or t["cmd"] != p["cmd"]:
                    ck.fail("tactics", w, "path does not extend the parent's path")
                pa, pb = p["range"]["byte"]
                ta, tb = t["range"]["byte"]
                if not (pa <= ta and tb <= pb):
                    ck.fail("tactics", w, "range not inside the parent's range")
        if t["depth"] != len(t["path"]) - 1:
            ck.fail("tactics", w, "depth != len(path) - 1")
        sib = [u for u in tacs[:i] if u["parent"] == t["parent"] and u["cmd"] == t["cmd"]]
        if t["path"][-1] != len(sib):
            ck.fail("tactics", w, f"sibling index {t['path'][-1]} but {len(sib)} earlier siblings")
        if ck.range_ok("tactics", w, src, t["range"]):
            a, b = t["range"]["byte"]
            if src.lean_text(a, b) != t["text"]:
                ck.fail("tactics", w, "text differs from the source slice")
        if t["ran"] != bool(t["runs"]):
            ck.fail("tactics", w, "ran disagrees with runs")
        for sid in t["runs"]:
            s = by_id.get(sid)
            if s is None:
                ck.fail("tactics", w, f"run {sid} is not a step")
                continue
            if s["kind"] != t["kind"] or s["range"] != t["range"] or s["tactic"] != t["id"]:
                ck.fail("tactics", w, f"run {sid} has another kind or range, or does not link back")
    for s in steps:
        if s["tactic"] is not None:
            t = t_by_id.get(s["tactic"])
            if t is None or s["id"] not in t["runs"]:
                ck.fail("tactics", f"{where} step {s['id']}", "links to a tactic that does not list it")
    # messages
    for i, m in enumerate(msgs):
        w = f"{where} msg {m.get('id')}"
        if m["id"] != i:
            ck.fail("messages", w, f"ids not dense: position {i}")
        ck.range_ok("messages", w, src, m["range"])
        start = m["range"]["byte"][0]
        best = None
        for s in steps:
            if s["canonical"] and contains(s["range"], start):
                a, b = s["range"]["byte"]
                cand = (b - a, s["depth"], s["id"])
                if best is None or cand[0] < best[0] or (cand[0] == best[0] and cand[1] > best[1]):
                    best = cand
        if m["step"] != (best[2] if best else None):
            ck.fail("messages", w, f"step {m['step']} but the innermost containing step is {best and best[2]}")
        tbest = None
        for t in tacs:
            if contains(t["range"], start):
                a, b = t["range"]["byte"]
                if tbest is None or b - a <= tbest[0]:
                    tbest = (b - a, t["id"])
        if m["tactic"] != (tbest[1] if tbest else None):
            ck.fail("messages", w, f"tactic {m['tactic']} but the innermost containing tactic is {tbest and tbest[1]}")
    errors = [m for m in msgs if m["severity"] == "error"]
    for kind, items, field in (("steps", steps, "step"), ("tactics", tacs, "tactic")):
        for x in items:
            own = [m["id"] for m in errors if m[field] == x["id"]]
            if x["error_msgs"] != own or x["error"] != bool(own):
                ck.fail("messages", f"{where} {kind[:-1]} {x['id']}", f"error_msgs {x['error_msgs']} but owned errors {own}")
            if x.get("range"):
                a, b = x["range"]["byte"]
                inside = any(a <= m["range"]["byte"][0] <= b for m in errors)
                if x["error_inside"] != inside:
                    ck.fail("messages", f"{where} {kind[:-1]} {x['id']}", "error_inside disagrees with the messages")
    # multi
    count = {}
    for s in steps:
        for iv in s["cursor_before"] + s["cursor_after"]:
            x, y = iv
            lo = bisect.bisect_left(src.char_starts, x)
            for c in src.char_starts[lo:]:
                if c >= y and not (x == y == c):
                    break
                count[c] = count.get(c, 0) + 1
                if x == y:
                    break
    multi = sum(1 for v in count.values() if v >= 2)
    if summ.get("multi_result_positions") != multi:
        ck.fail("multi", where, f"multi_result_positions {summ.get('multi_result_positions')} but intervals give {multi}")
    # manifest
    if manifest_row is not None:
        got = {"errors": str(sev("error")), "warnings": str(sev("warning")), "infos": str(sev("information")),
               "not_run": str(want["tactics_not_run"]), "multi": str(summ.get("multi_result_positions")),
               "messages": ",".join(f"{m['severity']}:{m['range']['start']['line'] + 1}" for m in msgs) or "-"}
        for k, v in got.items():
            if manifest_row.get(k) != v:
                ck.fail("manifest", where, f"{k} = {v}, MANIFEST.tsv says {manifest_row.get(k)}")
    return {"src": src, "decls": decls, "cmds": cmds, "steps": steps, "tacs": tacs, "msgs": msgs,
            "summ": summ}


def check_terms(ck, name, src, recs, steps_info):
    """The term records of one fixture (see the `terms` check in the module docstring)."""
    where = name + " (terms)"
    if not recs or recs[0].get("rec") != "file":
        ck.fail("terms", where, "first record is not `file`")
        return None
    f = recs[0]
    for k, v in {"format": TERMS_FORMAT, "file": name, "bytes": len(src.data)}.items():
        if f.get(k) != v:
            ck.fail("terms", where, f"file.{k} = {f.get(k)!r}, expected {v!r}")
    last = -1
    for i, r in enumerate(recs):
        o = TERMS_ORDER.get(r.get("rec"))
        if o is None:
            ck.fail("terms", where, f"record {i}: unknown kind {r.get('rec')!r}")
            continue
        if o < last:
            ck.fail("terms", where, f"record {i}: `{r['rec']}` after a later kind")
        last = o
    if recs[-1].get("rec") != "summary":
        ck.fail("terms", where, "last record is not `summary`")
        return None
    summ = recs[-1]
    binders = [r for r in recs if r["rec"] == "binder"]
    scopes = [r for r in recs if r["rec"] == "scope"]
    refs = [r for r in recs if r["rec"] == "ref"]
    cmds = steps_info["cmds"] if steps_info else []
    tac_ranges = [t["range"]["byte"] for t in (steps_info["tacs"] if steps_info else [])]
    tac_kinds = [(t["range"]["byte"], t["kind"]) for t in (steps_info["tacs"] if steps_info else [])]

    def innermost_tactic_kind(s, e):
        inside = [(te - ts, k) for (ts, te), k in tac_kinds if ts <= s and e <= te]
        return min(inside)[1] if inside else None
    cmd_starts = sorted((c["range"]["byte"][0], c["cmd"]) for c in cmds)
    names = {c["cmd"]: c.get("name") for c in cmds}

    def cmd_of(b):
        best = 0
        for start, c in cmd_starts:
            if start <= b:
                best = c
        return best

    def in_tac(s, e):
        return any(ts <= s and e <= te for ts, te in tac_ranges)

    def common(r, i):
        w = f"{where} {r['rec']} {i}"
        if not ck.range_ok("terms", w, src, r.get("range")):
            return None
        s, e = r["range"]["byte"]
        # a command's leading comment belongs to it in Lean's syntax: the start may lie before the
        # command's first token, so the command is the last one starting at or before the end
        c = cmd_of(max(s, e - 1) if e > s else s)
        if cmds and r.get("cmd") not in (c, cmd_of(s)):
            ck.fail("terms", w, f"cmd {r.get('cmd')} but byte {s} lies in command {c}")
        if cmds and r.get("decl") != names.get(r.get("cmd")):
            ck.fail("terms", w, f"decl {r.get('decl')!r} but command {r.get('cmd')} is {names.get(r.get('cmd'))!r}")
        if r.get("in_tactic") != in_tac(s, e):
            ck.fail("terms", w, f"in_tactic {r.get('in_tactic')} but the range is {'' if in_tac(s, e) else 'not '}inside a written tactic")
        return s, e

    def name_ok(r, i, text):
        n = r["name"]
        if "✝" in n:
            return
        if r["rec"] == "binder" and r["kind"] == "const":
            # an anonymous `example` / `instance` is declared at its keyword
            # a declaration whose identifier did not parse is `[anonymous]` at its keyword (v13)
            if not (n == text or n.endswith("." + text) or text in ("example", "instance")
                    or unescaped(n.split(".")[-1]) == unescaped(text.split(".")[-1])
                    or (n == ANONYMOUS and text in DECL_KEYWORDS)):
                ck.fail("terms", f"{where} binder {i}", f"constant {n!r} declared at text {text!r}")
        elif n != text:
            ck.fail("terms", f"{where} {r['rec']} {i}", f"name {n!r} but the range's text is {text!r}")

    binder_ranges = {"local": set(), "const": set()}
    prev = None
    for i, b in enumerate(binders):
        se = common(b, i)
        if se is None:
            continue
        if b["kind"] not in ("local", "const"):
            ck.fail("terms", f"{where} binder {i}", f"kind {b['kind']!r}")
            continue
        name_ok(b, i, src.text(*se))
        key = (se[0], se[1], b["name"], b["kind"])
        if prev is not None and key[:2] < prev[:2]:
            ck.fail("terms", f"{where} binder {i}", "binders not sorted by range")
        if prev == key:
            ck.fail("terms", f"{where} binder {i}", "duplicate binder")
        prev = key
        if b["pattern"] and (b["kind"] != "local" or (
                b["in_tactic"] and innermost_tactic_kind(*se) not in PATTERN_TACTIC_KINDS)):
            ck.fail("terms", f"{where} binder {i}",
                    "a pattern variable must be a local binder outside tactics, in a destructuring have / let or in a tactic match")
        binder_ranges[b["kind"]].add(tuple(se))
    prev = None
    multi = 0
    multi_ranges = set()
    for i, sc in enumerate(scopes):
        se = common(sc, i)
        if se is None:
            continue
        key = (se[0], se[1], json.dumps(sc["locals"], ensure_ascii=False))
        if prev is not None and key[:2] < prev[:2]:
            ck.fail("terms", f"{where} scope {i}", "scopes not sorted by range")
        if prev == key:
            ck.fail("terms", f"{where} scope {i}", "duplicate scope")
        if prev is not None and prev[:2] == key[:2]:
            multi += 1
            multi_ranges.add(key[:2])
        prev = key
    n_local = 0
    for i, r in enumerate(refs):
        se = common(r, i)
        if se is None:
            continue
        name_ok(r, i, src.text(*se))
        if r["kind"] == "local":
            n_local += 1
            if r["const"] is not None:
                ck.fail("terms", f"{where} ref {i}", "a local reference names a constant")
        elif r["kind"] == "const":
            if not r["const"]:
                ck.fail("terms", f"{where} ref {i}", "a constant reference without the constant")
        else:
            ck.fail("terms", f"{where} ref {i}", f"kind {r['kind']!r}")
            continue
        d = r.get("def")
        if d is not None:
            if ck.range_ok("terms", f"{where} ref {i} def", src, d):
                if tuple(d["byte"]) not in binder_ranges[r["kind"]]:
                    ck.fail("terms", f"{where} ref {i}", f"definition {d['byte']} is no {r['kind']} binder")
    want = {"binders": len(binders), "local_binders": sum(1 for b in binders if b["kind"] == "local"),
            "pattern_binders": sum(1 for b in binders if b["pattern"]), "scopes": len(scopes),
            "multi_scope_ranges": multi, "refs": len(refs), "local_refs": n_local,
            "const_refs": len(refs) - n_local}
    for k, v in want.items():
        if summ.get(k) != v:
            ck.fail("terms", where, f"summary.{k} = {summ.get(k)!r}, the records give {v}")
    # `multi_scope_ranges` counts the scope records beyond the first on a range (its name says
    # ranges); the number of ranges with more than one local context is computed here
    return dict(summ, ranges_with_several_contexts=len(multi_ranges))


def check_coverage(ck, files):
    kinds = {t["kind"] for f in files.values() for t in f["tacs"]}
    for label, kind in REQUIRED_TACTICS.items():
        if kind not in kinds:
            ck.fail("coverage", "all", f"no written tactic `{label}` ({kind})")
    dkinds = {d["kind"] for f in files.values() for d in f["decls"]}
    for k in REQUIRED_DECL_KINDS:
        if k not in dkinds:
            ck.fail("coverage", "all", f"no declaration of kind {k}")
    semi = astral = mid_fail = bullet_fail = nested_have = False
    unsolved = sorry = False
    term_mode = 0
    equation_defs = 0
    do_text = ""
    all_text = ""
    for name, f in files.items():
        src, tacs, msgs = f["src"], f["tacs"], f["msgs"]
        all_text += src.data.decode("utf-8")
        for t in tacs:
            later = [u for u in tacs if u["cmd"] == t["cmd"] and u["parent"] == t["parent"]
                     and u["path"][-1] == t["path"][-1] + 1]
            for u in later:
                gap = src.text(t["range"]["byte"][1], u["range"]["byte"][0])
                if ";" in gap and "\n" not in gap:
                    semi = True
                if t["error"] and not u["ran"]:
                    mid_fail = True
                if t["kind"] == "Lean.cdot" and t["error_inside"] and u["kind"] == "Lean.cdot" and u["ran"]:
                    bullet_fail = True
            if t["kind"] == "Lean.Parser.Tactic.tacticHave__" and any(u["parent"] == t["id"] for u in tacs):
                nested_have = True
            p = src.pos(t["range"]["byte"][0])
            if p is not None and p[1] != p[2]:
                astral = True
        for m in msgs:
            unsolved |= bool(m["unsolved_goals"])
            sorry |= m["severity"] == "warning" and "sorry" in m["text"]
        for d in f["decls"]:
            a, b = d["range"]["byte"]
            body = src.text(a, b)
            inside = [t for t in tacs if a <= t["range"]["byte"][0] < b]
            if d["kind"] == "theorem" and not inside and re.search(r"\b(fun|match|calc|show)\b", body):
                term_mode += 1
            if d["kind"] == "definition" and re.search(r"\n\s+\|", body) and ":=" not in body.split("\n")[0]:
                equation_defs += 1
            if re.search(r":=\s*do\b", body):
                do_text += body + "\n"
    checks = [
        (semi, "two tactics on one line separated by `;`"),
        (astral, "a tactic preceded on its line by a character outside the BMP (UTF-16 column != code-point column)"),
        (mid_fail, "a failing tactic followed by a tactic Lean did not run"),
        (bullet_fail, "a failure inside a bullet whose sibling bullet still ran"),
        (nested_have, "a `have … := by` with tactics nested in it"),
        (unsolved, "an `unsolved goals` error"),
        (sorry, "a `declaration uses sorry` warning"),
        (term_mode >= 3, "at least three term-mode theorems with fun/match/calc/show"),
        (equation_defs >= 2, "at least two definitions by pattern matching"),
    ]
    for ok, what in checks:
        if not ok:
            ck.fail("coverage", "all", f"missing: {what}")
    for ch in REQUIRED_CHARS:
        if ch not in all_text:
            ck.fail("coverage", "all", f"no fixture uses {ch!r}")
    for word in REQUIRED_DO_WORDS:
        if word not in do_text:
            ck.fail("coverage", "all", f"no `do` definition uses {word!r}")


# Labels of the README's "tactics used" column: the first word of the written tactic, except for the
# combinators that have no leading word.
TACTIC_LABELS = {"Lean.cdot": "·", "Lean.Parser.Tactic.paren": "( )", "Lean.Parser.Tactic.«tactic_<;>_»": "<;>"}
README_COLUMNS = 7
EOI_KIND = "Lean.Parser.Command.eoi"


def tactic_label(t):
    return TACTIC_LABELS.get(t["kind"]) or t["text"].split()[0]



def check_readme(ck, d, files):
    """The fixture directory's README.md must state what the records say."""
    path = os.path.join(d, "README.md")
    if not os.path.isfile(path):
        ck.fail("readme", d, "no README.md")
        return
    text = open(path, encoding="utf-8").read()
    rows = {}
    for line in text.splitlines():
        if not line.startswith("| `"):
            continue
        parts = re.split(r"(?<!\\)\|", line.strip())
        cells = [c.strip() for c in parts[1:-1]]
        name = cells[0].strip("`")
        if len(cells) != README_COLUMNS or not name.endswith(".lean"):
            continue
        if name in rows:
            ck.fail("readme", name, "two table rows")
        rows[name] = cells
    for name in rows:
        if name not in files:
            ck.fail("readme", name, "table row without checked records")
    for name, f in files.items():
        cells = rows.get(name)
        if cells is None:
            ck.fail("readme", name, "no table row in README.md")
            continue
        s = f["summ"]
        labels = []
        for t in f["tacs"]:
            lab = tactic_label(t)
            if lab not in labels:
                labels.append(lab)
        want = {
            "decls": (cells[2], str(s["decls"])),
            "tactics ran": (cells[3], f"{s['tactics_ran']}/{s['tactics']}"),
            "nodes / shown": (cells[4], f"{s['steps']} / {s['shown_steps']}"),
            "tactics used": (cells[5], ", ".join(labels) or "-"),
            "E / W": (cells[6], f"{s['errors']}/{s['warnings']}"),
        }
        for col, (got, exp) in want.items():
            if got != exp:
                ck.fail("readme", name, f"column `{col}` says {got!r}, the records give {exp!r}")
    flat = " ".join(text.split())
    tot = re.search(r"Totals: (\d+) declarations \((\d+) commands\), (\d+) written tactics \((\d+) run by "
                    r"Lean\), (\d+) tactic nodes, (\d+) of them shown at some cursor position, (\d+) errors "
                    r"and (\d+) warnings", flat)
    if tot is None:
        ck.fail("readme", "totals", "no totals sentence")
    else:
        fs = list(files.values())
        exp = [sum(f["summ"]["decls"] for f in fs),
               sum(1 for f in fs for c in f["cmds"] if c["kind"] != EOI_KIND),
               sum(f["summ"]["tactics"] for f in fs), sum(f["summ"]["tactics_ran"] for f in fs),
               sum(f["summ"]["steps"] for f in fs), sum(f["summ"]["shown_steps"] for f in fs),
               sum(f["summ"]["errors"] for f in fs), sum(f["summ"]["warnings"] for f in fs)]
        got = [int(x) for x in tot.groups()]
        if got != exp:
            ck.fail("readme", "totals", f"totals sentence says {got}, the records give {exp}")
    pos = re.search(r"at all ([\d,]+) character positions of the (\d+) files", flat)
    if pos is None:
        ck.fail("readme", "positions", "no sentence on the server cross-check's character positions")
    else:
        got = (int(pos.group(1).replace(",", "")), int(pos.group(2)))
        exp = (sum(len(f["src"].cursor_positions()) for f in files.values()), len(files))
        if got != exp:
            ck.fail("readme", "positions", f"says {got[0]} positions of {got[1]} files; the fixtures have {exp[0]} of {exp[1]}")
    terms = re.search(r"Term records: (\d+) binders \((\d+) of locals, (\d+) of them pattern variables\), "
                      r"(\d+) scopes \((\d+) ranges with more than one local context, (\d+) scope records "
                      r"beyond the first on such a range\), (\d+) references \((\d+) to locals, (\d+) to "
                      r"constants of the same file\)", flat)
    if terms is None:
        ck.fail("readme", "terms", "no sentence on the term records' totals")
    else:
        ts = [f["terms"] for f in files.values() if "terms" in f]
        keys = ["binders", "local_binders", "pattern_binders", "scopes", "ranges_with_several_contexts",
                "multi_scope_ranges", "refs", "local_refs", "const_refs"]
        exp = [sum(t[k] for t in ts) for k in keys]
        got = [int(x) for x in terms.groups()]
        if got != exp:
            ck.fail("readme", "terms", f"term totals sentence says {got}, the records give {exp}")


def check_dir(d):
    ck = Checker()
    leans = sorted(f for f in os.listdir(d) if f.endswith(".lean"))
    records = sorted(f for f in os.listdir(d) if f.endswith(".steps.jsonl"))
    manifest_path = os.path.join(d, "MANIFEST.tsv")
    manifest = read_manifest(manifest_path) if os.path.isfile(manifest_path) else None
    if manifest is None:
        ck.fail("pairing", d, "no MANIFEST.tsv")
        manifest = {}
    for r in records:
        if r[: -len(".steps.jsonl")] + ".lean" not in leans:
            ck.fail("pairing", r, "records without a fixture")
    for m in manifest:
        if m not in leans:
            ck.fail("pairing", m, "manifest row without a fixture")
    files = {}
    for name in leans:
        rec = os.path.join(d, name[:-5] + ".steps.jsonl")
        if not os.path.isfile(rec):
            ck.fail("pairing", name, "no records (.steps.jsonl)")
            continue
        if name not in manifest:
            ck.fail("pairing", name, "no MANIFEST.tsv row")
        src = Source(open(os.path.join(d, name), "rb").read())
        try:
            recs = load(rec)
        except (json.JSONDecodeError, OSError) as e:
            ck.fail("file", name, f"records unreadable: {e}")
            continue
        try:
            got = check_file(ck, name, src, recs, manifest.get(name))
        except (KeyError, TypeError, IndexError, ValueError) as e:
            ck.fail("file", name, f"malformed record: {type(e).__name__}: {e}")
            got = None
        if got is not None:
            files[name] = got
        terms_path = os.path.join(d, name[:-5] + ".terms.jsonl")
        if not os.path.isfile(terms_path):
            ck.fail("pairing", name, "no term records (.terms.jsonl)")
            continue
        try:
            trecs = load(terms_path)
            tsumm = check_terms(ck, name, src, trecs, got)
        except (json.JSONDecodeError, OSError) as e:
            ck.fail("terms", name, f"term records unreadable: {e}")
            tsumm = None
        except (KeyError, TypeError, IndexError, ValueError) as e:
            ck.fail("terms", name, f"malformed term record: {type(e).__name__}: {e}")
            tsumm = None
        if got is not None and tsumm is not None:
            got["terms"] = tsumm
    for t in sorted(f for f in os.listdir(d) if f.endswith(".terms.jsonl")):
        if t[: -len(".terms.jsonl")] + ".lean" not in leans:
            ck.fail("pairing", t, "term records without a fixture")
    check_coverage(ck, files)
    check_readme(ck, d, files)
    return ck.failures


# ---------------------------------------------------------------- planted faults (--self-test)

def edit_records(d, stem, fn):
    path = os.path.join(d, stem + ".steps.jsonl")
    recs = load(path)
    fn(recs)
    with open(path, "w", encoding="utf-8") as f:
        for r in recs:
            f.write(json.dumps(r, ensure_ascii=False, separators=(",", ":")) + "\n")


def first(recs, pred):
    for r in recs:
        if pred(r):
            return r
    raise ValueError("planted fault: no record to change")


def fault_utf16(d):
    def fn(recs):
        src = Source(open(os.path.join(d, "s09_unicode.lean"), "rb").read())
        for r in recs:
            if r["rec"] == "tactic":
                p = src.pos(r["range"]["byte"][0])
                if p[1] != p[2]:
                    r["range"]["start"]["character"] = p[2]
                    return
        raise ValueError("planted fault: no astral tactic")
    edit_records(d, "s09_unicode", fn)


def fault_summary(d):
    edit_records(d, "s03_intro_exact_apply", lambda recs: recs[-1].__setitem__("errors", recs[-1]["errors"] + 1))


def fault_drop_step(d):
    def fn(recs):
        i = [k for k, r in enumerate(recs) if r["rec"] == "step"][5]
        del recs[i]
    edit_records(d, "s07_structure_combinators", fn)


def fault_goal_count(d):
    def fn(recs):
        s = first(recs, lambda r: r["rec"] == "step" and r["n_after"] > 0)
        s["n_after"] += 1
    edit_records(d, "s05_induction_simp_omega", fn)


def fault_missing(d):
    os.remove(os.path.join(d, "s13_do_io.steps.jsonl"))


def fault_planted_error(d):
    def fn(recs):
        m = {"rec": "msg", "id": 0, "severity": "error",
             "range": first(recs, lambda r: r["rec"] == "tactic")["range"],
             "display_end": {"line": 0, "character": 0}, "step": None, "tactic": None,
             "unsolved_goals": False, "silent": False, "text": "planted"}
        recs.insert(len(recs) - 1, m)
        recs[-1]["errors"] += 1
    edit_records(d, "s06_have_show_specialize", fn)


def fault_drop_topic(d):
    # every fixture with a written `any_goals` (s08 and the later probes) leaves, with its records and
    # manifest row: the topic is then covered nowhere
    gone = []
    for f in sorted(os.listdir(d)):
        if f.endswith(".steps.jsonl") and any(
                r["rec"] == "tactic" and r["kind"] == REQUIRED_TACTICS["any_goals"]
                for r in load(os.path.join(d, f))):
            gone.append(f[: -len(".steps.jsonl")])
    if not gone:
        raise ValueError("planted fault: no fixture uses any_goals")
    for stem in gone:
        for ext in (".lean", ".steps.jsonl", ".terms.jsonl"):
            os.remove(os.path.join(d, stem + ext))
    path = os.path.join(d, "MANIFEST.tsv")
    lines = [l for l in open(path, encoding="utf-8") if l.split("\t")[0][: -len(".lean")] not in gone]
    open(path, "w", encoding="utf-8").writelines(lines)


def fault_cursor_rule(d):
    def fn(recs):
        s = first(recs, lambda r: r["rec"] == "step" and r["cursor_after"])
        s["cursor_after"][0][0] = s["range"]["byte"][0]
    edit_records(d, "s03_intro_exact_apply", fn)


def fault_msg_owner(d):
    def fn(recs):
        steps = {r["id"]: r for r in recs if r["rec"] == "step"}
        m = first(recs, lambda r: r["rec"] == "msg" and r["step"] is not None)
        m["step"] = steps[m["step"]]["parent"]
    edit_records(d, "s10_fail_mid", fn)


def fault_decl_byte(d):
    def fn(recs):
        r = first(recs, lambda r: r["rec"] == "decl")
        r["range"]["byte"][0] += 1
    edit_records(d, "s04_cases_rcases_obtain", fn)


def fault_run_link(d):
    def fn(recs):
        t = first(recs, lambda r: r["rec"] == "tactic" and len(r["runs"]) == 1)
        t["runs"] = []
    edit_records(d, "s07_structure_combinators", fn)


def fault_cursor_upper(d):
    def fn(recs):
        s = first(recs, lambda r: r["rec"] == "step" and r["cursor_after"] and r["trail_end"] + 12 < recs[0]["bytes"])
        s["cursor_after"][-1][1] = s["trail_end"] + 12
    edit_records(d, "s05_induction_simp_omega", fn)


def edit_readme(d, old, new):
    path = os.path.join(d, "README.md")
    text = open(path, encoding="utf-8").read()
    if text.count(old) != 1:
        raise ValueError(f"planted fault: {old!r} does not occur exactly once in README.md")
    open(path, "w", encoding="utf-8").write(text.replace(old, new))


def fault_readme_nodes(d):
    edit_readme(d, "| 6 | 12/12 | 101 / 36 | induction,", "| 6 | 12/12 | 101 / 37 | induction,")


def fault_readme_tactics(d):
    edit_readme(d, "| calc, exact, omega, refine |", "| calc, exact, refine |")


def fault_readme_totals(d):
    text = " ".join(open(os.path.join(d, "README.md"), encoding="utf-8").read().split())
    m = re.search(r"(\d+) tactic nodes,", text)
    if m is None:
        raise ValueError("planted fault: no totals sentence")
    edit_readme(d, f"{m.group(1)} tactic nodes", f"{int(m.group(1)) + 1} tactic nodes")


def edit_terms(d, stem, fn):
    path = os.path.join(d, stem + ".terms.jsonl")
    recs = load(path)
    fn(recs)
    with open(path, "w", encoding="utf-8") as f:
        for r in recs:
            f.write(json.dumps(r, ensure_ascii=False, separators=(",", ":")) + "\n")


def fault_terms_binder_range(d):
    """A binder's range widened to its whole binder group (`(p q : Prop)` instead of `p`)."""
    def fn(recs):
        src = Source(open(os.path.join(d, "s18_term_forms.lean"), "rb").read())
        b = first(recs, lambda r: r["rec"] == "binder" and r["kind"] == "local" and r["name"] == "q")
        s, e = b["range"]["byte"]
        b["range"]["byte"] = [s, e + 7]
        line, col, _ = src.pos(e + 7)
        b["range"]["end"] = {"line": line, "character": col}
    edit_terms(d, "s18_term_forms", fn)


def fault_terms_ref_def(d):
    """A reference to a shadowing local resolved to another binder (the definition moved)."""
    def fn(recs):
        refs = [r for r in recs if r["rec"] == "ref" and r["kind"] == "local"]
        a, b = refs[0], next(r for r in refs if r["def"]["byte"] != refs[0]["def"]["byte"])
        a["def"] = dict(b["def"])
        a["def"]["byte"] = [b["def"]["byte"][0], b["def"]["byte"][1] + 1]
    edit_terms(d, "s01_term_fun", fn)


def fault_terms_summary(d):
    def fn(recs):
        recs[-1]["local_refs"] += 1
    edit_terms(d, "s18_term_forms", fn)


def fault_terms_missing(d):
    os.remove(os.path.join(d, "s02_term_match_calc.terms.jsonl"))


def fault_terms_in_tactic(d):
    def fn(recs):
        sc = first(recs, lambda r: r["rec"] == "scope" and r["in_tactic"])
        sc["in_tactic"] = False
    edit_terms(d, "s03_intro_exact_apply", fn)


def fault_terms_pattern_in_tactic(d):
    def fn(recs):
        # `intro hpq` in s03: a binder inside a tactic that is no destructuring have / let
        b = first(recs, lambda r: r["rec"] == "binder" and r["kind"] == "local" and r["in_tactic"])
        b["pattern"] = True
    edit_terms(d, "s03_intro_exact_apply", fn)


def fault_readme_terms(d):
    flat_old = "references ("
    path = os.path.join(d, "README.md")
    text = open(path, encoding="utf-8").read()
    m = re.search(r"(\d+) references \(", " ".join(text.split()))
    if m is None:
        raise ValueError("planted fault: no term totals sentence")
    n = m.group(1)
    edit_readme(d, f"{n} {flat_old}", f"{int(n) + 1} {flat_old}")


FAULTS = [
    ("UTF-16 column replaced by the code-point column (astral line)", fault_utf16, "tactics"),
    ("summary error count off by one", fault_summary, "summary"),
    ("one step record deleted", fault_drop_step, "steps"),
    ("n_after off by one", fault_goal_count, "steps"),
    ("records of one fixture missing", fault_missing, "pairing"),
    ("an error planted in a clean fixture", fault_planted_error, "manifest"),
    ("every fixture with any_goals removed", fault_drop_topic, "coverage"),
    ("cursor_after starting at the tactic's own start", fault_cursor_rule, "steps"),
    ("cursor_after reaching past the trailing whitespace", fault_cursor_upper, "steps"),
    ("message owner moved to the parent step", fault_msg_owner, "messages"),
    ("declaration start byte shifted", fault_decl_byte, "decls"),
    ("run list of a tactic emptied", fault_run_link, "tactics"),
    ("README table: shown nodes of s05 off by one", fault_readme_nodes, "readme"),
    ("README table: a tactic dropped from s17's tactics used", fault_readme_tactics, "readme"),
    ("README totals: tactic nodes off by one", fault_readme_totals, "readme"),
    ("terms: a binder's range widened past its name", fault_terms_binder_range, "terms"),
    ("terms: a reference's definition moved off its binder", fault_terms_ref_def, "terms"),
    ("terms: summary local_refs off by one", fault_terms_summary, "terms"),
    ("terms: the term records of one fixture missing", fault_terms_missing, "pairing"),
    ("terms: in_tactic cleared on a scope inside a tactic", fault_terms_in_tactic, "terms"),
    ("terms: a binder of `intro` marked as a pattern variable", fault_terms_pattern_in_tactic, "terms"),
    ("README term totals: references off by one", fault_readme_terms, "readme"),
]


def copy_fixtures(src_dir, dst_dir):
    for f in os.listdir(src_dir):
        if f.endswith(".lean") or f.endswith(".steps.jsonl") or f.endswith(".terms.jsonl") or f in (
                "MANIFEST.tsv", "README.md"):
            shutil.copy(os.path.join(src_dir, f), os.path.join(dst_dir, f))


def self_test(d):
    clean = check_dir(d)
    if clean:
        print(f"self-test: the unchanged records already fail {len(clean)} checks; fix them first")
        for c, w, what in clean[:20]:
            print(f"  {c}: {w}: {what}")
        return 1
    missed = 0
    for label, fn, expect in FAULTS:
        with tempfile.TemporaryDirectory(prefix="infoview-oracle-fault.") as tmp:
            copy_fixtures(d, tmp)
            fn(tmp)
            got = check_dir(tmp)
        caught = sorted({c for c, _, _ in got})
        if expect in caught:
            print(f"caught  {label}: by {expect} (all failing checks: {', '.join(caught)})")
        else:
            missed += 1
            print(f"MISSED  {label}: expected {expect}, failing checks: {', '.join(caught) or 'none'}")
    print(f"self-test: {len(FAULTS) - missed} of {len(FAULTS)} planted faults caught")
    return 1 if missed else 0


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--dir", default=DEFAULT_DIR)
    ap.add_argument("--self-test", action="store_true")
    args = ap.parse_args()
    if not os.path.isdir(args.dir):
        print(f"check_records.py: no directory {args.dir}", file=sys.stderr)
        return 2
    if args.self_test:
        return self_test(args.dir)
    failures = check_dir(args.dir)
    for c, w, what in failures:
        print(f"FAIL {c}: {w}: {what}")
    n = len([f for f in os.listdir(args.dir) if f.endswith(".lean")])
    if failures:
        print(f"check_records: {len(failures)} failures over {n} fixtures")
        return 1
    print(f"check_records: all checks passed over {n} fixtures")
    return 0


if __name__ == "__main__":
    sys.exit(main())
