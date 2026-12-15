#!/usr/bin/env python3
"""check_export_names.py: the gates of the Lean-side probes of wave E1, step S2 (`e1-lean-probes`).

usage:
  check_export_names.py nested --export FILE --census TSV --lean-hash FILE --out PREFIX [--second FILE]
      Gate G12-DUMP (Lean side). FILE is `librarydump export-names`' export of the nested blocks with
      parameters (RECORDS.md section 11). Counts, from the records alone, the inductive blocks whose
      types have numNested > 0 and numParams > 0, their types and their recursors (expected before the
      run, from the census TSV of `numNested`/`numParams`/`types` per block: blocks = census rows,
      types = sum of `types`, recursors = types + sum of `numNested`), checks that every census name
      is a type of one of these blocks and that the auxiliary recursors are `rec_1` .. `rec_<n>` of
      the block's first type; then CONST-HASH: `check_const_hash.py` against `libraryprobe hash` of
      the same import and level (every exported constant compared, 0 differing, 0 exported constants
      that Lean's environment lacks; Lean's constants that a name-list export leaves out are not a
      failure); with --second, the two runs are byte-identical.
  check_export_names.py ids --ids FILE [--second FILE] [--vectors FILE]
      The id hash vectors (`librarydump hash-vectors --ids-only`, RECORDS.md section 7). Every row of
      the id kinds must have the form written in the design (e1-kernel-design.DECISION.md K1.c, K1.h)
      before the run: hash (FVarId.mk n) = hash (MVarId.mk n) = hash (LMVarId.mk n) =
      mixHash 0 (Name.hash n) (the derived `Hashable` of a one-field structure,
      Lean/Elab/Deriving/Hashable.lean:41-55); Expr.hash (.fvar) = (mixHash 13 id) mod 2^32,
      Expr.hash (.mvar) = (mixHash 17 id) mod 2^32 (Lean/Expr.lean:486-487), Level.hash (.mvar) =
      (mixHash 2237 id) mod 2^32 (Lean/Level.lean:100); the data words: fvar h | 1<<40 (hasFVar),
      mvar h | 1<<41 (hasExprMVar), level mvar h | 1<<32 (hasMVar), sort of a level mvar
      (mixHash 11 lh) mod 2^32 | 1<<42 (hasLevelMVar). `Name.hash` is taken from the file's own
      `name` row AND from the Python port of `check_hash.py` (both must agree); with --vectors, every
      `name` row of FILE that the full vector file has must be equal there.
  check_export_names.py mdata-expected --records FILE [--records FILE]… --out PREFIX
      The expected value of G-MDATA-SYNTAX, from the records alone (written before the probe runs):
      the distinct `ofSyntax` value texts of the `mdata` records of the files (the text each record
      holds, `reprStr` of the `DataValue`), per file and in union. Writes PREFIX.texts.jsonl (one JSON
      string per line, sorted by UTF-8 bytes) and PREFIX.summary.tsv.
  check_export_names.py mdata --probe FILE --expected-texts FILE [--second FILE] [--out PREFIX]
      The `librarydump mdata-syntax` output (RECORDS.md section 12): one line per distinct value,
      sorted, unique, keys exactly the expected texts; and a second route: an independent parser of
      the record text (`reprStr` of `Lean.DataValue.ofSyntax`, Lean's derived `Repr` of `Syntax`,
      `SourceInfo`, `Substring.Raw`, `String.Pos.Raw`, `Syntax.Preresolved`, `Name`) rebuilds every
      value's tree, which must equal the probe's JSON; with --second, byte-identical runs.
  check_export_names.py edge --export FILE --commands FILE --out PREFIX
      The edge file (`librarydump file` over gates/edge/Edge.lean): per command, whether real Lean
      accepted it (its error messages) and the constants it added; per inductive type of the export,
      its result sort (the level after the type's pi telescope, as recorded: whether it is a literal
      `Sort`), the recursors with their `k` flag and whether the motive's universe is a new level
      parameter (large elimination) or `Sort 0`, and the mutual blocks. A summary; no gate value.

Every subcommand exits 0 when its checks pass, 1 when one fails, 2 on wrong usage.
"""
import argparse
import collections
import hashlib
import json
import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import check_hash  # noqa: E402  (the Python port of Lean's hash functions, wave E0 gate G-2)

M32 = (1 << 32) - 1


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def repeat_check(out, first, second):
    if not second:
        return True
    h1, h2 = sha256(first), sha256(second)
    ok = h1 == h2
    out.append(f"repeat\t{'PASS' if ok else 'FAIL'}\tsha256 {h1} {h2}")
    return ok


# ---------------------------------------------------------------- nested (G12-DUMP)

def read_names(path):
    """Name texts by `in` index of an export (index 0 = anonymous)."""
    keys = [()]
    with open(path, encoding="utf-8") as f:
        for line in f:
            if '"in"' not in line:
                continue
            j = json.loads(line)
            if "in" not in j:
                continue
            if j["in"] != len(keys):
                raise SystemExit(f"name index {j['in']} out of order")
            if "str" in j:
                keys.append(keys[j["str"]["pre"]] + (j["str"]["str"],))
            else:
                keys.append(keys[j["num"]["pre"]] + (j["num"]["i"],))
    return keys


def key_text(k):
    return json.dumps(list(k), separators=(",", ":"), ensure_ascii=False)


def cmd_nested(a):
    out = []
    ok = True
    census = []
    with open(a.census, encoding="utf-8") as f:
        for line in f:
            p = line.rstrip("\n").split("\t")
            if len(p) < 6:
                continue
            fields = dict(x.split("=", 1) for x in p[2:])
            census.append((tuple(json.loads(p[1])), int(fields["numNested"]), int(fields["numParams"]),
                           int(fields["types"])))
    exp_blocks = len(census)
    exp_types = sum(c[3] for c in census)
    exp_recs = exp_types + sum(c[1] for c in census)
    out.append(f"expected\tblocks={exp_blocks} types={exp_types} recursors={exp_recs} (census {a.census})")
    keys = read_names(a.export)
    blocks = []
    kinds = collections.Counter()
    with open(a.export, encoding="utf-8") as f:
        for line in f:
            j = json.loads(line)
            if "in" in j or "il" in j or "ie" in j:
                continue
            # a declaration record has exactly one key (RECORDS.md section 2.5)
            k = next(iter(j))
            if k == "inductive":
                d = j["inductive"]
                kinds["induct"] += len(d["types"])
                kinds["ctor"] += len(d["ctors"])
                kinds["rec"] += len(d["recs"])
                blocks.append(d)
            elif k != "meta":
                kinds[k] += 1
    nested = [d for d in blocks if d["types"][0]["numNested"] > 0 and d["types"][0]["numParams"] > 0]
    got_types = sum(len(d["types"]) for d in nested)
    got_recs = sum(len(d["recs"]) for d in nested)
    good = (len(nested), got_types, got_recs) == (exp_blocks, exp_types, exp_recs)
    out.append(f"counts\t{'PASS' if good else 'FAIL'}\tblocks={len(nested)} types={got_types} recursors={got_recs}")
    ok &= good
    type_names = {keys[t["name"]] for d in nested for t in d["types"]}
    missing = [c[0] for c in census if c[0] not in type_names]
    out.append(f"census_names\t{'PASS' if not missing else 'FAIL'}\tmissing={len(missing)} {[key_text(m) for m in missing[:5]]}")
    ok &= not missing
    # per block: the census fields, the auxiliary recursors rec_1 .. rec_n of the first type
    bad = []
    by_first = {c[0]: c for c in census}
    for d in nested:
        first = keys[d["types"][0]["name"]]
        c = by_first.get(first)
        nn = d["types"][0]["numNested"]
        if c is None or (c[1], c[2], c[3]) != (nn, d["types"][0]["numParams"], len(d["types"])):
            bad.append(f"{key_text(first)} census {c}")
        recs = sorted(keys[r["name"]] for r in d["recs"])
        want = sorted([keys[t["name"]] + ("rec",) for t in d["types"]] + [first + (f"rec_{i}",) for i in range(1, nn + 1)])
        if recs != want:
            bad.append(f"{key_text(first)} recursors {[key_text(r) for r in recs]}")
        out.append(f"block\t{key_text(first)}\ttypes={len(d['types'])}\tnumParams={d['types'][0]['numParams']}"
                   f"\tnumNested={nn}\trecursors={len(d['recs'])}\tctors={len(d['ctors'])}")
    out.append(f"blocks\t{'PASS' if not bad else 'FAIL'}\tbad={len(bad)} {bad[:3]}")
    ok &= not bad
    mutual = [key_text(keys[d["types"][0]["name"]]) for d in blocks if len(d["types"]) > 1]
    out.append(f"mutual_blocks\t{len(mutual)}\t{mutual}")
    out.append("records\t" + json.dumps(dict(sorted(kinds.items()))))
    # CONST-HASH through check_const_hash.py (Lean's constants that a name list leaves out are expected)
    os.makedirs(os.path.dirname(os.path.abspath(a.out)), exist_ok=True)
    empty = a.out + ".no-excluded.txt"
    with open(empty, "w", encoding="utf-8"):
        pass
    r = subprocess.run([sys.executable, "-I", os.path.join(HERE, "check_const_hash.py"), "--export", a.export,
                        "--lean-hash", a.lean_hash, "--excluded", empty, "--out", a.out + ".const-hash"],
                       capture_output=True, text=True)
    stats = {}
    with open(a.out + ".const-hash.stats.tsv", encoding="utf-8") as f:
        for line in f:
            k, v = line.rstrip("\n").split("\t")
            stats[k] = int(v)
    n_consts = sum(kinds.values())
    good = (stats.get("compared") == n_consts and stats.get("differing", 0) == 0
            and stats.get("export_not_in_lean", 0) == 0 and stats.get("equal") == n_consts)
    out.append(f"const_hash\t{'PASS' if good else 'FAIL'}\texport_constants={n_consts} compared={stats.get('compared')} "
               f"equal={stats.get('equal')} differing={stats.get('differing', 0)} not_in_lean={stats.get('export_not_in_lean', 0)} "
               f"lean_not_in_name_list={stats.get('lean_not_in_export', 0)} (check_const_hash exit {r.returncode}: "
               f"its own verdict counts the constants a name list leaves out)")
    ok &= good
    ok &= repeat_check(out, a.export, a.second)
    return finish(out, ok, "G12-DUMP", a.out)


def finish(out, ok, gate, prefix):
    out.append(f"{gate}: {'PASS' if ok else 'FAIL'}")
    text = "\n".join(out) + "\n"
    sys.stdout.write(text)
    if prefix:
        with open(prefix + ".report.txt", "w", encoding="utf-8") as f:
            f.write(text)
    return 0 if ok else 1


# ---------------------------------------------------------------- ids

ID_KINDS = ("fvar_id", "mvar_id", "lmvar_id", "expr_fvar", "expr_mvar", "level_mvar",
            "expr_fvar_data", "expr_mvar_data", "level_mvar_data", "expr_sort_lmvar", "expr_sort_lmvar_data")


def expected_id_value(kind, nh):
    idh = check_hash.mix64(0, nh)
    if kind in ("fvar_id", "mvar_id", "lmvar_id"):
        return idh
    if kind == "expr_fvar":
        return check_hash.mix64(13, idh) & M32
    if kind == "expr_mvar":
        return check_hash.mix64(17, idh) & M32
    if kind == "level_mvar":
        return check_hash.mix64(2237, idh) & M32
    if kind == "expr_fvar_data":
        return (check_hash.mix64(13, idh) & M32) | (1 << 40)
    if kind == "expr_mvar_data":
        return (check_hash.mix64(17, idh) & M32) | (1 << 41)
    if kind == "level_mvar_data":
        return (check_hash.mix64(2237, idh) & M32) | (1 << 32)
    lh = check_hash.mix64(2237, idh) & M32
    if kind == "expr_sort_lmvar":
        return check_hash.mix64(11, lh) & M32
    if kind == "expr_sort_lmvar_data":
        return (check_hash.mix64(11, lh) & M32) | (1 << 42)
    raise SystemExit(f"unknown id kind {kind}")


def cmd_ids(a):
    out = []
    ok = True
    name_rows = {}
    id_rows = []
    counts = collections.Counter()
    with open(a.ids, encoding="utf-8") as f:
        for line in f:
            kind, inp, val = line.rstrip("\n").split("\t")
            counts[kind] += 1
            if kind == "name":
                name_rows[inp] = int(val)
            elif kind in ID_KINDS:
                id_rows.append((kind, inp, int(val)))
            else:
                out.append(f"unexpected_kind\t{kind}")
                ok = False
    # the input field is the JSON string of the name key (RECORDS.md section 7), hence two loads
    port_bad = [k for k, v in name_rows.items() if check_hash.name_hash(json.loads(json.loads(k))) != v]
    out.append(f"name_rows\t{'PASS' if not port_bad else 'FAIL'}\trows={len(name_rows)} port_mismatches={len(port_bad)} {port_bad[:3]}")
    ok &= not port_bad
    bad = []
    no_name = []
    for kind, inp, val in id_rows:
        if inp not in name_rows:
            no_name.append(inp)
            continue
        if expected_id_value(kind, name_rows[inp]) != val:
            bad.append(f"{kind} {inp} {val}")
    per_kind = {k: counts[k] for k in ID_KINDS}
    same = len(set(per_kind.values())) == 1 and per_kind["fvar_id"] == len(name_rows)
    out.append(f"kinds\t{'PASS' if same else 'FAIL'}\t" + json.dumps(per_kind) + f" names={len(name_rows)}")
    ok &= same
    out.append(f"form\t{'PASS' if not bad and not no_name else 'FAIL'}\tid_rows={len(id_rows)} not_of_the_form={len(bad)} "
               f"without_name_row={len(no_name)} {bad[:3]}")
    ok &= not bad and not no_name
    if a.vectors:
        diff, found = [], 0
        with open(a.vectors, encoding="utf-8") as f:
            for line in f:
                if not line.startswith("name\t"):
                    continue
                _, inp, val = line.rstrip("\n").split("\t")
                if inp in name_rows:
                    found += 1
                    if name_rows[inp] != int(val):
                        diff.append(inp)
        out.append(f"vectors\t{'PASS' if not diff else 'FAIL'}\tname rows also in {os.path.basename(a.vectors)}: {found}, differing {len(diff)}")
        ok &= not diff
    ok &= repeat_check(out, a.ids, a.second)
    return finish(out, ok, "IDS", a.out)


# ---------------------------------------------------------------- mdata-expected

OFSYNTAX = "Lean.DataValue.ofSyntax"


def cmd_mdata_expected(a):
    union = set()
    rows = []
    for path in a.records:
        texts, recs = set(), 0
        with open(path, encoding="utf-8") as f:
            for line in f:
                if '"mdata"' not in line:
                    continue
                j = json.loads(line)
                m = j.get("mdata")
                if "ie" not in j or not isinstance(m, dict):
                    continue
                hit = False
                for v in m["data"].values():
                    if v.startswith(OFSYNTAX):
                        texts.add(v)
                        hit = True
                recs += hit
        rows.append((path, recs, len(texts), len(texts - union)))
        union |= texts
    with open(a.out + ".texts.jsonl", "w", encoding="utf-8") as f:
        for t in sorted(union, key=lambda s: s.encode("utf-8")):
            f.write(json.dumps(t, ensure_ascii=False) + "\n")
    lines = ["file\trecords_with_ofSyntax\tdistinct_texts\tnew_texts"]
    lines += [f"{os.path.basename(p)}\t{r}\t{d}\t{n}" for (p, r, d, n) in rows]
    lines.append(f"UNION\t\t{len(union)}\t")
    with open(a.out + ".summary.tsv", "w", encoding="utf-8") as f:
        f.write("\n".join(lines) + "\n")
    print("\n".join(lines))
    return 0


# ---------------------------------------------------------------- mdata (second route: a parser of the record text)

class ReprParser:
    """Parses the `reprStr` text of a `Lean.DataValue.ofSyntax` value (Lean's derived `Repr`
    instances: Init/Meta/Defs.lean:388-389 for `Syntax.Preresolved` and `Syntax`, KVMap.lean:25 for
    `DataValue`; `Substring.Raw` and `String.Pos.Raw` Init/Data/Repr.lean:407-411; `Name`
    Init/Meta/Defs.lean:276-284; strings `String.quote` / `Char.quoteCore` Init/Data/Repr.lean:360)
    into the JSON tree `librarydump mdata-syntax` writes (RECORDS.md section 12)."""

    def __init__(self, text):
        self.t = text
        self.toks = self.tokenize(text)
        self.i = 0

    @staticmethod
    def tokenize(s):
        toks, i, n = [], 0, len(s)
        while i < n:
            c = s[i]
            if c.isspace():
                i += 1
            elif c == '"':
                j, buf = i + 1, []
                while s[j] != '"':
                    if s[j] == "\\":
                        e = s[j + 1]
                        if e == "n":
                            buf.append("\n"); j += 2
                        elif e == "t":
                            buf.append("\t"); j += 2
                        elif e in "\\\"'":
                            buf.append(e); j += 2
                        elif e == "x":
                            buf.append(chr(int(s[j + 2:j + 4], 16))); j += 4
                        elif e == "r":
                            buf.append("\r"); j += 2
                        else:
                            raise ValueError(f"escape \\{e}")
                    else:
                        buf.append(s[j]); j += 1
                toks.append(("str", "".join(buf)))
                i = j + 1
            elif c == "`":
                j = i + 1
                while j < n and not s[j].isspace() and s[j] not in ",)]":
                    if s[j] == "«":
                        j = s.index("»", j) + 1
                    else:
                        j += 1
                toks.append(("bq", s[i + 1:j]))
                i = j
            elif s.startswith("#[", i):
                toks.append(("p", "#[")); i += 2
            elif s.startswith(":=", i):
                toks.append(("p", ":=")); i += 2
            elif c in "()[],{}":
                toks.append(("p", c)); i += 1
            elif c.isdigit():
                j = i
                while j < n and s[j].isdigit():
                    j += 1
                toks.append(("num", int(s[i:j]))); i = j
            else:
                j = i
                while j < n and not s[j].isspace() and s[j] not in "()[],{}\"`":
                    j += 1
                toks.append(("w", s[i:j])); i = j
        return toks

    def peek(self):
        return self.toks[self.i] if self.i < len(self.toks) else (None, None)

    def take(self, kind=None, val=None):
        t = self.peek()
        if (kind is not None and t[0] != kind) or (val is not None and t[1] != val):
            raise ValueError(f"expected {kind} {val} at token {self.i}, got {t}")
        self.i += 1
        return t[1]

    def opt_paren(self, f):
        if self.peek() == ("p", "("):
            self.take("p", "(")
            r = f()
            self.take("p", ")")
            return r
        return f()

    def value(self):
        self.take("w", OFSYNTAX)
        s = self.opt_paren(self.syntax)
        if self.i != len(self.toks):
            raise ValueError("trailing tokens")
        return s

    def seq(self, open_, f):
        self.take("p", open_)
        xs = []
        if self.peek() == ("p", "]"):
            self.take("p", "]")
            return xs
        while True:
            xs.append(f())
            if self.peek() == ("p", ","):
                self.take("p", ",")
                continue
            self.take("p", "]")
            return xs

    def syntax(self):
        w = self.take("w")
        if w == "Lean.Syntax.missing":
            return {"missing": {}}
        if w == "Lean.Syntax.node":
            info = self.opt_paren(self.info)
            kind = self.name_arg()
            args = self.seq("#[", lambda: self.opt_paren(self.syntax))
            return {"node": {"info": info, "kind": kind, "args": args}}
        if w == "Lean.Syntax.atom":
            info = self.opt_paren(self.info)
            return {"atom": {"info": info, "val": self.take("str")}}
        if w == "Lean.Syntax.ident":
            info = self.opt_paren(self.info)
            raw = self.rawsub()
            val = self.name_arg()
            pre = self.seq("[", lambda: self.opt_paren(self.preresolved))
            return {"ident": {"info": info, "rawVal": raw, "val": val, "preresolved": pre}}
        raise ValueError(f"syntax constructor {w}")

    def info(self):
        w = self.take("w")
        if w == "Lean.SourceInfo.none":
            return {"none": {}}
        if w == "Lean.SourceInfo.original":
            leading = self.rawsub()
            pos = self.pos()
            trailing = self.rawsub()
            end = self.pos()
            return {"original": {"leading": leading, "pos": pos, "trailing": trailing, "endPos": end}}
        if w == "Lean.SourceInfo.synthetic":
            pos = self.pos()
            end = self.pos()
            b = self.take("w")
            if b not in ("true", "false"):
                raise ValueError(f"canonical flag {b}")
            return {"synthetic": {"pos": pos, "endPos": end, "canonical": b == "true"}}
        raise ValueError(f"source info constructor {w}")

    def pos(self):
        self.take("p", "{")
        self.take("w", "byteIdx")
        self.take("p", ":=")
        n = self.take("num")
        self.take("p", "}")
        return n

    def rawsub(self):
        s = self.take("str")
        self.take("w", ".toRawSubstring")
        return s

    def preresolved(self):
        w = self.take("w")
        if w == "Lean.Syntax.Preresolved.namespace":
            return {"namespace": self.name_arg()}
        if w == "Lean.Syntax.Preresolved.decl":
            n = self.name_arg()
            fields = self.seq("[", lambda: self.take("str"))
            return {"decl": {"name": n, "fields": fields}}
        raise ValueError(f"preresolved constructor {w}")

    def name_arg(self):
        t = self.peek()
        if t[0] == "bq":
            self.i += 1
            return split_bq(t[1])
        if t == ("w", "Lean.Name.anonymous"):
            self.i += 1
            return []
        self.take("p", "(")
        w = self.take("w")
        p = self.name_arg()
        if w == "Lean.Name.mkStr":
            r = p + [self.take("str")]
        elif w == "Lean.Name.mkNum":
            r = p + [self.take("num")]
        else:
            raise ValueError(f"name constructor {w}")
        self.take("p", ")")
        return r


def split_bq(s):
    """The components of a backtick name (`Name.toString` with `«»` escapes; only string components
    print this way, Init/Meta/Defs.lean:276-284)."""
    comps, cur, i = [], [], 0
    while i < len(s):
        c = s[i]
        if c == "«":
            j = s.index("»", i)
            cur.append(s[i + 1:j])
            i = j + 1
        elif c == ".":
            comps.append("".join(cur)); cur = []; i += 1
        else:
            cur.append(c); i += 1
    comps.append("".join(cur))
    return comps


def cmd_mdata(a):
    out = []
    ok = True
    expected = []
    with open(a.expected_texts, encoding="utf-8") as f:
        expected = [json.loads(l) for l in f if l.strip()]
    keys, order_bad, parse_bad, tree_bad, shape_bad = [], 0, [], [], 0
    prev = None
    with open(a.probe, encoding="utf-8") as f:
        for line in f:
            j = json.loads(line)
            if set(j) != {"repr", "syntax"}:
                shape_bad += 1
                continue
            k = j["repr"]
            if prev is not None and not prev.encode("utf-8") < k.encode("utf-8"):
                order_bad += 1
            prev = k
            keys.append(k)
            try:
                tree = ReprParser(k).value()
            except (ValueError, IndexError) as e:
                parse_bad.append(f"{e}: {k[:80]!r}")
                continue
            if tree != j["syntax"]:
                tree_bad.append(k[:120])
    exp_set, got_set = set(expected), set(keys)
    count_ok = len(keys) == len(expected)
    out.append(f"count\t{'PASS' if count_ok else 'FAIL'}\tprobe={len(keys)} expected={len(expected)} (from the records, written before the run)")
    missing, extra = exp_set - got_set, got_set - exp_set
    out.append(f"keys\t{'PASS' if not missing and not extra else 'FAIL'}\tunmatched_record_texts={len(missing)} extra_probe_values={len(extra)}")
    out.append(f"shape\t{'PASS' if not shape_bad and not order_bad else 'FAIL'}\tbad_lines={shape_bad} out_of_order={order_bad}")
    out.append(f"second_route\t{'PASS' if not parse_bad and not tree_bad else 'FAIL'}\tparsed={len(keys) - len(parse_bad)} "
               f"parse_failures={len(parse_bad)} trees_differing={len(tree_bad)} {parse_bad[:2]} {tree_bad[:2]}")
    ok &= count_ok and not missing and not extra and not shape_bad and not order_bad and not parse_bad and not tree_bad
    ok &= repeat_check(out, a.probe, a.second)
    return finish(out, ok, "MDATA-SYNTAX", a.out)


# ---------------------------------------------------------------- edge

def cmd_edge(a):
    out = []
    keys = read_names(a.export)
    levels = [("zero",)]
    exprs = []
    inds = []
    with open(a.export, encoding="utf-8") as f:
        for line in f:
            j = json.loads(line)
            if "il" in j:
                if "succ" in j:
                    levels.append(("succ", j["succ"]))
                elif "max" in j:
                    levels.append(("max",) + tuple(j["max"]))
                elif "imax" in j:
                    levels.append(("imax",) + tuple(j["imax"]))
                else:
                    levels.append(("param", j["param"]))
            elif "ie" in j:
                exprs.append(j)
            elif "inductive" in j:
                inds.append(j["inductive"])

    def lvl(i):
        l = levels[i]
        if l[0] == "zero":
            return "0"
        if l[0] == "succ":
            return f"succ({lvl(l[1])})"
        if l[0] == "param":
            return ".".join(str(c) for c in keys[l[1]])
        return f"{l[0]}({lvl(l[1])}, {lvl(l[2])})"

    def result(e):
        while True:
            r = exprs[e]
            if "forallE" in r:
                e = r["forallE"]["body"]
            elif "sort" in r:
                return "Sort " + lvl(r["sort"])
            elif "mdata" in r:
                e = r["mdata"]["expr"]
            else:
                head = r
                while "app" in head:
                    head = exprs[head["app"]["fn"]]
                if "const" in head:
                    return "not a Sort: " + ".".join(str(c) for c in keys[head["const"]["name"]]) + " ..."
                return "not a Sort: " + next(iter(head))

    out.append("type\tresult_sort_as_recorded\tblock_types\trecursor\tk\trec_level_params\ttype_level_params")
    for d in inds:
        for t in d["types"]:
            name = ".".join(str(c) for c in keys[t["name"]])
            recs = [r for r in d["recs"] if keys[r["name"]][:-1] == keys[t["name"]]]
            for r in recs or [None]:
                out.append("\t".join([name, result(t["type"]), str(len(d["types"])),
                                      ".".join(str(c) for c in keys[r["name"]]) if r else "-",
                                      str(r["k"]) if r else "-",
                                      str(len(r["levelParams"])) if r else "-", str(len(t["levelParams"]))]))
    cmds = []
    with open(a.commands, encoding="utf-8") as f:
        for line in f:
            j = json.loads(line)
            if j.get("rec") != "command":
                continue
            errs = [m for m in j.get("messages", []) if m.get("severity") == "error"]
            consts = [c["text"] for c in j.get("constants", [])]
            cmds.append((j["cmd"], j.get("range"), len(consts), len(errs),
                         (errs[0].get("text", "") if errs else "").replace("\n", " ")[:160]))
    out.append("cmd\trange\tconstants_added\terrors\tfirst_error")
    for c in cmds:
        out.append("\t".join(str(x) for x in c))
    text = "\n".join(out) + "\n"
    sys.stdout.write(text)
    with open(a.out + ".summary.tsv", "w", encoding="utf-8") as f:
        f.write(text)
    return 0


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    p = sub.add_parser("nested")
    p.add_argument("--export", required=True)
    p.add_argument("--census", required=True)
    p.add_argument("--lean-hash", required=True)
    p.add_argument("--out", required=True)
    p.add_argument("--second")
    p = sub.add_parser("ids")
    p.add_argument("--ids", required=True)
    p.add_argument("--second")
    p.add_argument("--vectors")
    p.add_argument("--out")
    p = sub.add_parser("mdata-expected")
    p.add_argument("--records", action="append", required=True)
    p.add_argument("--out", required=True)
    p = sub.add_parser("mdata")
    p.add_argument("--probe", required=True)
    p.add_argument("--expected-texts", required=True)
    p.add_argument("--second")
    p.add_argument("--out")
    p = sub.add_parser("edge")
    p.add_argument("--export", required=True)
    p.add_argument("--commands", required=True)
    p.add_argument("--out", required=True)
    a = ap.parse_args()
    return {"nested": cmd_nested, "ids": cmd_ids, "mdata-expected": cmd_mdata_expected,
            "mdata": cmd_mdata, "edge": cmd_edge}[a.cmd](a)


if __name__ == "__main__":
    sys.exit(main())
