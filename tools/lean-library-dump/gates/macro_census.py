#!/usr/bin/env python3
"""Wave E0 part 1e (gate G-4): the macro sources of Init and the macro census of the yardstick.

Usage (one command reproduces everything; no location is built in):
  macro_census.py --library DIR --trees DIR --src DIR --file-out DIR --sim FILE --sim-needs FILE
                  --plan FILE --out DIR [STEM...]

  --library   the private-level library dump of part 1b (Init.ndjson, Init.extra.ndjson,
              tables.private/{macro,decl_range,module}.jsonl)
  --trees     the trees of part 1h (<module path>.jsonl.gz, goldparse v3 output)
  --src       Lean's source root (src/lean of the pinned toolchain), for byte offsets
  --file-out  the `librarydump file --async false` outputs of the yardstick (part 1f,
              <stem>.commands.jsonl with `macroCalls`); a recording of the other mode, or one
              without the macro calls, is refused (exit 2)
  --sim       the yardstick simulation result (simulate_rev.out.json: per milestone, the
              declarations it completes, as `name@sNN`)
  --sim-needs the simulation's input (analysis.json: `file#cmd:name` -> feature needs)
  --plan      PLAN-elab-core.md (its D6 list of program macros with their milestones is read as
              text: lines `- <what> (`File.lean:N...`)` under the `- M2:` / `- M3:` / `- M4:` items)
  STEM...     the yardstick files (default: every <stem>.commands.jsonl of --file-out except s18)

Outputs in --out:
  macro-sources.tsv  every `macroAttribute` entry of Init (D6: rules keyed by the entries and tied to
                     their declarations by declaration range): entry position, syntax kind, macro
                     declaration, module, declaration range (line, column, byte), the containing
                     command of the module's tree (index, kind, byte range) and the class below.
  census.tsv         every macro the yardstick commands run (gatekeeper GK-7): an expansion of
                     their info trees (`MacroExpansionInfo`, with the declaration
                     `expandMacroImpl?` picks), an expansion inside an alternative Lean undid
                     (a `macroCalls` record with status ok that the info tree does not show:
                     `first`, `<;>`, `try`, a macro rule that a later one replaced), or a call
                     where the macro declined (`unsupported`) or failed (`error`). Columns: class,
                     syntax kind, declaration, defining module and command, the number of
                     reaching commands, the first milestone among them (simulation), the D6
                     milestone where D6 names it, reaching_commands (committed or undone
                     expansions), reached_only_uncommitted (the flag: commands that reach it only
                     in an undone alternative), declined_commands.
  commands.tsv       every yardstick command with its expansions (`attributed`), its undone
                     expansions (`uncommitted`) and its declined calls (`declined`), each
                     attributed to a class and declaration.
  summary.json       counts; `unmapped`, `unclassified` and `verify_problems` must be 0 (gate G-4).

Verification (also alone, for the planted faults of gate G-7): every mapped row of
macro-sources.tsv is re-derived from the trees (`verify_sources`, alone `--verify-only TSV`), and
every row of commands.tsv from the `file` outputs and census.tsv (`verify_commands`, alone
`--verify-commands TSV` with census.tsv taken from --out).

Classes (decided from the defining command's tree, never from a name):
  template       a `notation` or mixfix command, or a `macro_rules`/`macro` whose every right-hand
                 side is a syntax quotation (node kind ending in `.quot`) splicing only pattern
                 variables (`$x`, not `$(code)`) and token antiquotations (`%$tk`: the child after
                 the `$` atom is the spliced one); a `macro_rules` is judged by its own match
                 alternatives only, not by `match` alternatives inside its quotations;
  program        a `macro_rules`/`macro` with a right-hand side that is not such a quotation, or a
                 declaration carrying the `macro` attribute (Lean code);
  builtin        the declaration is not in the environment of the file (a `builtin_macro` of
                 Lean/Elab, registered by the Lean binary itself);
  elaborator     no macro of the kind applies (`expandMacroImpl?` returns none): an elaborator
                 recorded the expansion itself (`withMacroExpansion`), e.g. the anonymous
                 constructor; it is the elaborator's business, not a macro's.
"""
import argparse
import collections
import gzip
import json
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from lib_names import read_names, name_key, name_text, root_files  # noqa: E402

KIND_EOI = ["Lean", "Parser", "Command", "eoi"]


# ---------------------------------------------------------------- canonical tree text
def tokenize(s):
    i, n = 0, len(s)
    while i < n:
        c = s[i]
        if c in " \n\t":
            i += 1
        elif c in "()[]":
            yield c
            i += 1
        elif c == '"':
            j = i + 1
            while j < n and s[j] != '"':
                j += 2 if s[j] == "\\" else 1
            yield ("str", s[i:j + 1])
            i = j + 1
        elif c == "«":
            j = s.index("»", i)
            yield ("id", s[i + 1:j])
            i = j + 1
        else:
            j = i
            while j < n and s[j] not in " \n\t()[]":
                j += 1
            yield ("id", s[i:j])
            i = j


def parse_tree(text):
    """Nested lists: a node is ["node", kind, children], a null node ["null", children], a leaf
    ("str"|"id", text)."""
    toks = list(tokenize(text))
    pos = [0]

    def item():
        t = toks[pos[0]]
        pos[0] += 1
        if t == "(":
            head = toks[pos[0]]
            pos[0] += 1
            kids = []
            while toks[pos[0]] != ")":
                kids.append(item())
            pos[0] += 1
            return ["node", head[1], kids]
        if t == "[":
            kids = []
            while toks[pos[0]] != "]":
                kids.append(item())
            pos[0] += 1
            return ["null", kids]
        return t
    return item()


def own_alternatives(cmd):
    """The `matchAlt` nodes of a `macro_rules` command itself: the children of the null node of its
    own `matchAlts` child. `match` alternatives inside a quotation on a right-hand side are part
    of the syntax the macro produces, not alternatives of the macro."""
    out = []
    for k in cmd[2] if cmd[0] == "node" else []:
        if isinstance(k, list) and k[0] == "node" and k[1] == "Lean.Parser.Term.matchAlts":
            for g in k[2]:
                if isinstance(g, list) and g[0] == "null":
                    out.extend(a for a in g[1] if isinstance(a, list) and a[0] == "node"
                               and a[1] == "Lean.Parser.Term.matchAlt")
    return out


def nodes_of(tree, kind):
    out = []

    def go(t):
        if isinstance(t, list):
            if t[0] == "node" and t[1] == kind:
                out.append(t)
            for k in (t[2] if t[0] == "node" else t[1]):
                go(k)
    go(tree)
    return out


DOLLAR = ("str", '"$"')


def spliced_child(kids):
    """The spliced child of an antiquotation node: the child after its first `"$"` atom, past the
    null node that holds further `$`s (`mkAntiquot`, `Lean/Parser/Basic.lean`: `"$"`, the `$`s,
    the term or identifier, the optional `:name`). A token antiquotation (`tk%$t`,
    `tokenAntiquotFn`) has the token and `"%"` before its `"$"`, and no null node after it."""
    for i, k in enumerate(kids):
        if k == DOLLAR:
            j = i + 1
            if j < len(kids) and isinstance(kids[j], list) and kids[j][0] == "null":
                j += 1
            return kids[j] if j < len(kids) else None
    return None


def code_antiquots(t):
    """Antiquotations that splice the result of Lean code (`$(f x)`) rather than a pattern
    variable (`$x`, `$x:term`, a token antiquotation `tk%$t`): a node whose kind ends in `antiquot`
    and whose spliced child (`spliced_child`) is not an identifier."""
    out = []

    def go(u):
        if isinstance(u, list):
            kids = u[2] if u[0] == "node" else u[1]
            if u[0] == "node" and u[1].endswith("antiquot"):
                spliced = spliced_child(kids)
                if spliced is not None and not (isinstance(spliced, tuple) and spliced[0] == "id"):
                    out.append(u[1])
            for k in kids:
                go(k)
    go(t)
    return out


def is_quot(t):
    """A syntax quotation whose antiquotations only splice pattern variables: the right-hand side
    of a template rule."""
    return (isinstance(t, list) and t[0] == "node" and t[1].endswith(".quot")
            and not code_antiquots(t))


def after_arrow(kids):
    """The child after the last `"=>"` atom."""
    idx = [i for i, k in enumerate(kids) if k == ("str", '"=>"')]
    if not idx or idx[-1] + 1 >= len(kids):
        return None
    return kids[idx[-1] + 1]


MACRO_KINDS = {"Lean.Parser.Command.notation", "Lean.Parser.Command.mixfix", "Lean.Parser.Command.macro",
               "Lean.Parser.Command.macro_rules", "Lean.Parser.Command.binderPredicate",
               "Lean.Parser.Command.syntaxAbbrev", "Lean.Parser.Command.declaration"}

# set by main: the syntax kinds that have a macro (macroAttribute keys of the library); a command
# of such a kind is a command macro, and the macros it defines are generated by Lean code
COMMAND_MACRO_KINDS = set()


def classify_command(kind, tree_text):
    """(class, reason) of a macro-defining command."""
    if kind in ("Lean.Parser.Command.notation", "Lean.Parser.Command.mixfix"):
        return "template", kind.rsplit(".", 1)[1]
    tree = parse_tree(tree_text)
    return classify_tree(kind, tree)


def classify_tree(kind, tree):
    if kind in ("Lean.Parser.Command.notation", "Lean.Parser.Command.mixfix"):
        return "template", kind.rsplit(".", 1)[1]
    if kind == "Lean.Parser.Command.in":
        # `set_option … in <command>`: the inner macro-defining command decides
        for k in sorted(MACRO_KINDS - {"Lean.Parser.Command.declaration"}):
            inner = nodes_of(tree, k)
            if inner:
                cls, why = classify_tree(k, inner[0])
                return cls, f"in: {why}"
    if kind in COMMAND_MACRO_KINDS:
        return "program", f"generated by the command macro {kind}"
    if kind == "Lean.Parser.Command.macro_rules":
        alts = own_alternatives(tree)
        rhss = [a[2][-1] for a in alts]
        if alts and all(is_quot(r) for r in rhss):
            return "template", f"macro_rules, {len(alts)} quotation alternative(s)"
        return "program", f"macro_rules, {sum(1 for r in rhss if not is_quot(r))} of {len(alts)} alternative(s) not a quotation"
    if kind == "Lean.Parser.Command.macro":
        tails = nodes_of(tree, "Lean.Parser.Command.macroTail")
        rhs = after_arrow(tails[0][2]) if tails else after_arrow(tree[2])
        inner = rhs
        if isinstance(rhs, list) and rhs[0] == "node" and rhs[1] == "Lean.Parser.Command.macroRhs":
            inner = rhs[2][0] if len(rhs[2]) == 1 else rhs
        if is_quot(inner):
            return "template", "macro, quotation right-hand side"
        return "program", "macro, right-hand side is Lean code"
    if kind == "Lean.Parser.Command.declaration":
        return "program", "declaration with the macro attribute"
    # another macro-generating command (e.g. `binder_predicate`): template when the right-hand
    # side after its `=>` is a quotation
    rhs = after_arrow(tree[2])
    if is_quot(rhs):
        return "template", f"{kind.rsplit('.', 1)[1]}, quotation right-hand side"
    return "program", f"defined by {kind}"


# ---------------------------------------------------------------- sources
class Sources:
    def __init__(self, src, trees):
        self.src, self.trees = src, trees
        self.text, self.lines, self.cmds = {}, {}, {}

    def module_path(self, mod):
        return "/".join(str(c) for c in mod)

    def byte_of(self, mod, line, col):
        p = self.module_path(mod)
        if p not in self.lines:
            with open(os.path.join(self.src, p + ".lean"), "rb") as fh:
                data = fh.read().replace(b"\r\n", b"\n")
            starts, off = [], 0
            for ln in data.split(b"\n"):
                starts.append((off, ln))
                off += len(ln) + 1
            self.lines[p] = starts
        starts = self.lines[p]
        if line - 1 >= len(starts):
            return None
        off, ln = starts[line - 1]
        return off + len(ln.decode("utf-8")[:col].encode("utf-8"))

    def commands(self, mod):
        p = self.module_path(mod)
        if p not in self.cmds:
            path = os.path.join(self.trees, p + ".jsonl.gz")
            rows = []
            if os.path.exists(path):
                with gzip.open(path, "rt", encoding="utf-8") as fh:
                    for line in fh:
                        r = json.loads(line)
                        if r.get("type") == "cmd":
                            rows.append(r)
            self.cmds[p] = rows if os.path.exists(path) else None
        return self.cmds[p]

    def containing(self, mod, byte):
        cmds = self.commands(mod)
        if cmds is None:
            return None, "no tree file"
        for r in cmds:
            s, e = r["range"]
            if s <= byte < e or (s == e == byte):
                return r, None
        return None, "no command contains the position"


# ---------------------------------------------------------------- milestones
def sim_milestones(sim_path, needs_path):
    """(stem, cmd) -> (declaration label, milestone) of the yardstick simulation.

    The keys `file#cmd:name` and their feature needs come from the simulation's input
    (analysis.json); the milestone at which a declaration is complete from its result
    (simulate_rev.out.json rows, `name@sNN` per milestone). A command whose needs are all
    `parse:` features (or none) is complete before M2 ("start"); the result lists only the
    others, so a `name@sNN` (unnamed commands are `-`) then names one command."""
    with open(sim_path, encoding="utf-8") as fh:
        rows = json.load(fh)["rows"]
    with open(needs_path, encoding="utf-8") as fh:
        needs = json.load(fh)["needs"]
    first = {}
    for m, _total, added in rows:
        for a in added:
            name, f = a.rsplit("@", 1)
            first.setdefault((f, name), m)
    out = {}
    for key, ns in needs.items():
        fname, rest = key.split("#", 1)
        cmd, name = rest.split(":", 1)
        stem = fname[:-len(".lean")]
        if all(n.startswith("parse:") for n in ns):
            m = "start"
        else:
            m = first.get((stem.split("_")[0], name), "")
        out[(stem, int(cmd))] = (name, m)
    return out


def d6_items(plan_path):
    """(milestone, what, file, line) from the D6 list of the plan."""
    out = []
    with open(plan_path, encoding="utf-8") as fh:
        text = fh.read()
    start = text.find("**Program macros, and the")
    end = text.find("- **User macros.**", start)
    if start < 0 or end < 0:
        return out
    cur, last_file = None, None
    for line in text[start:end].splitlines():
        m = re.match(r"\s*- (M\d):", line)
        if m:
            cur = m.group(1)
            continue
        if cur and re.match(r"\s*- ", line):
            for fm in re.finditer(r"`([A-Za-z/]*\.lean)?:(\d+)(?:-(\d+))?", line):
                f = fm.group(1) or last_file
                if fm.group(1):
                    last_file = fm.group(1)
                lo = int(fm.group(2))
                hi = int(fm.group(3) or lo)
                out.append((cur, line.strip()[2:], f, lo, hi))
    return out


def d6_for(items, mod, cmd):
    """D6 milestone of a defining command: an item whose file ends the module path and whose line
    lies in the command's lines."""
    if cmd is None:
        return ""
    p = "/".join(str(c) for c in mod) + ".lean"
    for m, _what, f, lo, hi in items:
        if f and p.endswith(f) and not (hi < cmd["line"] or lo > cmd["end_line"]):
            return m
    return ""


# ---------------------------------------------------------------- verification
def verify_sources(tsv_path, srcs):
    """Re-derive every mapped row of macro-sources.tsv from the trees: the command index exists,
    the declaration's byte lies in the command's range, the command defines macros (its kind is
    one of MACRO_KINDS, a `set_option … in` around one, or a command macro: a syntax kind with a
    macroAttribute entry; a declaration only with the `macro` attribute), and a `macro_rules`
    command mentions the entry's syntax kind in a quotation pattern. Returns the problems."""
    problems = []
    with open(tsv_path, encoding="utf-8") as fh:
        head = fh.readline().rstrip("\n").split("\t")
        for line in fh:
            row = dict(zip(head, line.rstrip("\n").split("\t")))
            if not row.get("cmd"):
                continue
            mod = tuple(json.loads(row["decl_module"]))
            cmds = srcs.commands(mod) or []
            i = int(row["cmd"])
            if i >= len(cmds):
                problems.append(f"{row['decl']}: command {i} does not exist")
                continue
            c = cmds[i]
            b = int(row["byte"])
            if not (c["range"][0] <= b < c["range"][1]):
                problems.append(f"{row['decl']}: byte {b} outside command {i} {c['range']}")
            inner_ok = c["kind"] == "Lean.Parser.Command.in" and any(
                nodes_of(parse_tree(c["tree"]), k) for k in MACRO_KINDS)
            if c["kind"] not in MACRO_KINDS and c["kind"] not in COMMAND_MACRO_KINDS and not inner_ok:
                problems.append(f"{row['decl']}: command {i} is a {c['kind']}")
            elif c["kind"] == "Lean.Parser.Command.declaration" and "macro" not in c["tree"]:
                problems.append(f"{row['decl']}: declaration {i} has no macro attribute")
            elif c["kind"] == "Lean.Parser.Command.macro_rules":
                last = str(json.loads(row["syntax_kind"])[-1])
                if last not in c["tree"]:
                    problems.append(f"{row['decl']}: macro_rules {i} does not mention {last}")
    return problems


def verify_commands(tsv_path, census_path, file_out):
    """Re-derive every row of commands.tsv from the `file` outputs and census.tsv: per command, the
    expansions of its info tree in order, then its macro calls the info tree does not show (`ok`:
    an expansion Lean undid; otherwise the macro declined or failed), each with the class and
    declaration census.tsv gives its macro (by declaration, or by syntax kind for an elaborator
    expansion). Returns the problems."""
    cls = {}
    with open(census_path, encoding="utf-8") as fh:
        head = fh.readline().rstrip("\n").split("\t")
        for line in fh:
            r = dict(zip(head, line.rstrip("\n").split("\t")))
            cls[r["decl"] or ("kind", r["syntax_kind"])] = r["class"]
    problems = []
    cache = {}
    seen = set()
    with open(tsv_path, encoding="utf-8") as fh:
        head = fh.readline().rstrip("\n").split("\t")
        for line in fh:
            r = dict(zip(head, line.rstrip("\n").split("\t")))
            if r["file"] not in cache:
                with open(os.path.join(file_out, r["file"] + ".commands.jsonl"), encoding="utf-8") as g:
                    cache[r["file"]] = {c["cmd"]: c for c in map(json.loads, g) if c["rec"] == "command"}
            c = cache[r["file"]].get(int(r["cmd"]))
            if c is None:
                problems.append(f"{r['file']}#{r['cmd']}: no such command")
                continue
            seen.add((r["file"], int(r["cmd"])))

            def item(kind_key, decl):
                kind = name_text(json.loads(kind_key))
                dn = name_text(json.loads(decl["name"])) if decl else ""
                return f"{kind}={cls.get(dn or ('kind', kind), '?')}:{dn or '-'}"
            want = [item(e["kind"], e["decl"]) for e in c["macroExpansions"]]
            calls = c.get("macroCalls") or []
            unc = [item(x["kind"], x["decl"]) for x in calls if x["status"] == "ok" and not x["inInfoTree"]]
            dec = [item(x["kind"], x["decl"]) + ":" + x["status"] for x in calls if x["status"] != "ok"]
            for col, n_col, w in (("attributed", "expansions", want), ("uncommitted", "uncommitted_expansions", unc),
                                  ("declined", "declined_calls", dec)):
                got = r[col].split(" | ") if r[col] else []
                if got != w or int(r[n_col]) != len(w):
                    problems.append(f"{r['file']}#{r['cmd']}: column {col} differs from the file output")
    for f, cmds in cache.items():
        for k, c in cmds.items():
            if json.loads(c["kind"]) != KIND_EOI and (f, k) not in seen:
                problems.append(f"{f}#{k}: command missing from commands.tsv")
    return problems


# ---------------------------------------------------------------- main
def main():
    ap = argparse.ArgumentParser()
    for a in ("--library", "--trees", "--src", "--file-out", "--sim", "--sim-needs", "--plan", "--out"):
        ap.add_argument(a, required=True)
    ap.add_argument("stems", nargs="*")
    ap.add_argument("--verify-only", help="only re-check this macro-sources.tsv (planted-fault runs)")
    ap.add_argument("--verify-commands", help="only re-check this commands.tsv against --file-out and "
                    "the census.tsv in --out (planted-fault runs)")
    a = ap.parse_args()
    if a.verify_commands:
        problems = verify_commands(a.verify_commands, os.path.join(a.out, "census.tsv"), a.file_out)
        print(f"verify: {len(problems)} problem(s) {problems[:5]}")
        print("G-4:", "PASS" if not problems else "FAIL")
        return 0 if not problems else 1
    if a.verify_only:
        names = read_names(root_files(a.library))
        with open(os.path.join(a.library, "tables.private", "macro.jsonl"), encoding="utf-8") as fh:
            for line in fh:
                COMMAND_MACRO_KINDS.add(name_text(names[json.loads(line)["key"]]))
        problems = verify_sources(a.verify_only, Sources(a.src, a.trees))
        print(f"verify: {len(problems)} problem(s) {problems[:5]}")
        print("G-4:", "PASS" if not problems else "FAIL")
        return 0 if not problems else 1
    os.makedirs(a.out, exist_ok=True)
    names = read_names(root_files(a.library))
    tp = os.path.join(a.library, "tables.private")

    def rows(t):
        with open(os.path.join(tp, t + ".jsonl"), encoding="utf-8") as fh:
            return [json.loads(l) for l in fh if l.strip()]
    for r in rows("macro"):
        COMMAND_MACRO_KINDS.add(name_text(names[r["key"]]))
    ranges = {}
    for r in rows("decl_range"):
        ranges[names[r["name"]]] = (names[r["module"]], r["range"]["pos"]["line"], r["range"]["pos"]["column"])
    srcs = Sources(a.src, a.trees)
    d6 = d6_items(a.plan)

    def locate(decl):
        """(module, line, col, byte, cmd, problem) of a declaration."""
        if decl not in ranges:
            return None, None, None, None, None, "no declaration range"
        mod, line, col = ranges[decl]
        b = srcs.byte_of(mod, line, col)
        cmd, prob = srcs.containing(mod, b) if b is not None else (None, "position outside the file")
        return mod, line, col, b, cmd, prob

    # ---- macro sources: every macroAttribute entry of Init
    out_rows, unmapped = [], []
    for r in rows("macro"):
        decl, key, entry_mod = names[r["declName"]], names[r["key"]], names[r["module"]]
        mod, line, col, b, cmd, prob = locate(decl)
        cls, why = classify_command(cmd["kind"], cmd["tree"]) if cmd else ("", "")
        if cmd is None:
            unmapped.append((name_text(decl), prob))
        out_rows.append("\t".join([
            name_key(entry_mod), str(r["pos"]), name_key(key), name_key(decl),
            name_key(mod) if mod else "", str(line), str(col), str(b),
            str(cmd["i"]) if cmd else "", cmd["kind"] if cmd else "",
            json.dumps(cmd["range"]) if cmd else "", cls, why, prob or ""]))
    with open(os.path.join(a.out, "macro-sources.tsv"), "w", encoding="utf-8") as fh:
        fh.write("entry_module\tentry_pos\tsyntax_kind\tdecl\tdecl_module\tline\tcolumn\tbyte\tcmd\tcmd_kind\tcmd_range\tclass\treason\tproblem\n")
        fh.write("\n".join(out_rows) + "\n")

    # ---- census over the yardstick
    stems = a.stems or sorted(f[:-len(".commands.jsonl")] for f in os.listdir(a.file_out)
                              if f.endswith(".commands.jsonl") and not f.startswith("s18"))
    sim = sim_milestones(a.sim, a.sim_needs)
    census = {}
    cmd_lines = []
    n_cmds = n_exp = 0
    unclassified = []
    def entry(kind, d):
        """The census entry of an expansion or call (`d` = its `decl` record or None)."""
        if d is None:
            key = ("elaborator", kind)
            if key not in census:
                census[key] = {"class": "elaborator", "decl": "", "kind": kind, "module": "", "cmd": None,
                               "reason": "expandMacroImpl? returns none"}
        elif not d["inEnv"]:
            dn = name_text(json.loads(d["name"]))
            key = ("builtin", dn)
            if key not in census:
                census[key] = {"class": "builtin", "decl": dn, "kind": kind, "module": "", "cmd": None,
                               "reason": "not in the file's environment (builtin_macro)"}
        else:
            dcomps = tuple(json.loads(d["name"]))
            dn = name_text(dcomps)
            key = ("macro", dn)
            if key not in census:
                mod, line, col, b, cmd, prob = locate(dcomps)
                if cmd is None:
                    cls, why = "", f"unmapped: {prob}"
                    unclassified.append(dn)
                else:
                    cls, why = classify_command(cmd["kind"], cmd["tree"])
                census[key] = {"class": cls, "decl": dn, "kind": kind, "module": name_text(mod) if mod else "",
                               "modc": mod, "cmd": cmd, "reason": why}
        ent = census[key]
        for f in ("users", "uncommitted", "declined", "ms"):
            ent.setdefault(f, set())
        return ent

    n_uncommitted = n_declined = 0
    for stem in stems:
        with open(os.path.join(a.file_out, stem + ".commands.jsonl"), encoding="utf-8") as fh:
            recs = [json.loads(l) for l in fh if l.strip()]
        summ = [r for r in recs if r["rec"] == "summary"]
        if not summ or summ[0].get("elabAsync") is not False or summ[0].get("macroCallsRecorded") is not True:
            sys.stderr.write(f"macro_census: {stem}: not a recording with --async false and the macro calls "
                             "(summary elabAsync / macroCallsRecorded); refusing\n")
            return 2
        for r in recs:
            if r["rec"] != "command" or json.loads(r["kind"]) == KIND_EOI:
                continue
            n_cmds += 1
            label, milestone = sim.get((stem, r["cmd"]), ("?", ""))
            user = f"{stem}#{r['cmd']}"
            attrs, unc, dec = [], [], []
            # committed: the expansions of the command's info tree
            for e in r["macroExpansions"]:
                n_exp += 1
                kind = name_text(json.loads(e["kind"]))
                ent = entry(kind, e["decl"])
                ent["users"].add(user)
                if milestone:
                    ent["ms"].add(milestone)
                attrs.append(f"{kind}={ent['class']}:{ent['decl'] or '-'}")
            # the calls the info tree does not show: an expansion in an alternative Lean undid (or a
            # probe that keeps no info), and the calls where the macro declined or failed
            for c in r["macroCalls"]:
                if c["status"] == "ok" and c["inInfoTree"]:
                    continue
                kind = name_text(json.loads(c["kind"]))
                ent = entry(kind, c["decl"])
                item = f"{kind}={ent['class']}:{ent['decl'] or '-'}"
                if c["status"] == "ok":
                    n_uncommitted += 1
                    ent["uncommitted"].add(user)
                    if milestone:
                        ent["ms"].add(milestone)
                    unc.append(item)
                else:
                    n_declined += 1
                    ent["declined"].add(user)
                    dec.append(f"{item}:{c['status']}")
            cmd_lines.append("\t".join([stem, str(r["cmd"]), label, milestone, str(len(attrs)), " | ".join(attrs),
                                        str(len(unc)), " | ".join(unc), str(len(dec)), " | ".join(dec)]))
    order = {"template": 0, "program": 1, "builtin": 2, "elaborator": 3, "": 4}
    lines = []
    counts = collections.Counter()
    for key, e in sorted(census.items(), key=lambda kv: (order[kv[1]["class"]], kv[1]["kind"], kv[1]["decl"])):
        counts[e["class"]] += 1
        cmd = e["cmd"]
        first_m = min(e["ms"], key=lambda m: -1 if m == "start" else int(m[1:])) if e["ms"] else ""
        reaching = e["users"] | e["uncommitted"]
        lines.append("\t".join([e["class"], e["kind"], e["decl"], e["module"],
                                f"{cmd['i']}:{cmd['kind']}:{cmd['line']}-{cmd['end_line']}" if cmd else "",
                                e["reason"], str(len(reaching)), first_m,
                                d6_for(d6, e.get("modc"), cmd) if cmd else "",
                                " ".join(sorted(reaching)),
                                " ".join(sorted(e["uncommitted"] - e["users"])),
                                " ".join(sorted(e["declined"]))]))
    with open(os.path.join(a.out, "census.tsv"), "w", encoding="utf-8") as fh:
        fh.write("class\tsyntax_kind\tdecl\tmodule\tdefining_command\treason\tcommands\tfirst_milestone\t"
                 "d6_milestone\treaching_commands\treached_only_uncommitted\tdeclined_commands\n")
        fh.write("\n".join(lines) + "\n")
    with open(os.path.join(a.out, "commands.tsv"), "w", encoding="utf-8") as fh:
        fh.write("file\tcmd\tdecl\tmilestone\texpansions\tattributed\tuncommitted_expansions\tuncommitted\t"
                 "declined_calls\tdeclined\n")
        fh.write("\n".join(cmd_lines) + "\n")
    by_class_users = collections.Counter()
    for e in census.values():
        by_class_users[e["class"]] += len(e["users"] | e["uncommitted"])
    reached = [e for e in census.values() if e["class"] in ("template", "program") and (e["users"] | e["uncommitted"])]
    program_reached = sorted(e["decl"] for e in reached if e["class"] == "program")
    program_no_d6 = sorted(e["decl"] for e in reached if e["class"] == "program"
                           and not (d6_for(d6, e.get("modc"), e["cmd"]) if e["cmd"] else ""))
    declined_program_no_d6 = sorted(
        e["decl"] for e in census.values() if e["class"] == "program" and e["declined"]
        and not (e["users"] | e["uncommitted"]) and not (d6_for(d6, e.get("modc"), e["cmd"]) if e["cmd"] else ""))
    summary = {
        "macro_attribute_entries": len(out_rows), "macro_sources_mapped": len(out_rows) - len(unmapped),
        "unmapped": len(unmapped), "unmapped_list": unmapped[:50],
        "source_classes": dict(collections.Counter(r.split("\t")[11] for r in out_rows)),
        "yardstick_files": len(stems), "yardstick_commands": n_cmds, "expansions": n_exp,
        "uncommitted_expansions": n_uncommitted, "declined_calls": n_declined,
        "census_entries": dict(counts), "command_uses_by_class": dict(by_class_users),
        "reached_template_or_program": len(reached), "reached_program": program_reached,
        "program_share_of_reached_macros": (len(program_reached) / len(reached)) if reached else 0,
        "reached_program_not_in_d6": program_no_d6,
        "declined_only_program_not_in_d6": declined_program_no_d6,
        "unclassified": len(unclassified), "unclassified_list": unclassified,
        "d6_items": [list(x) for x in d6],
    }
    with open(os.path.join(a.out, "summary.json"), "w", encoding="utf-8") as fh:
        json.dump(summary, fh, indent=1, ensure_ascii=False, sort_keys=True)
    print(json.dumps({k: v for k, v in summary.items() if k not in ("unmapped_list", "d6_items")}, ensure_ascii=False, sort_keys=True))
    problems = verify_sources(os.path.join(a.out, "macro-sources.tsv"), srcs)
    problems += verify_commands(os.path.join(a.out, "commands.tsv"), os.path.join(a.out, "census.tsv"), a.file_out)
    summary["verify_problems"] = len(problems)
    summary["verify_problem_list"] = problems[:50]
    with open(os.path.join(a.out, "summary.json"), "w", encoding="utf-8") as fh:
        json.dump(summary, fh, indent=1, ensure_ascii=False, sort_keys=True)
    print(f"verify: {len(problems)} problem(s) {problems[:5]}")
    ok = not unmapped and not unclassified and not problems
    print("G-4:", "PASS" if ok else "FAIL")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
