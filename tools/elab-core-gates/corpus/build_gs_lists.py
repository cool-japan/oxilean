#!/usr/bin/env python3
"""Wave E0 step 4a: the candidate lists of the second corpus (plan D14, G-S) for Init and Std.

One command reproduces every list from files (no location is built in):

  build_gs_lists.py --library DIR --trees DIR --src-lean DIR --lean-lib DIR --std-consts FILE
                    --attr-entries FILE --d15 FILE --out DIR
                    [--prelude-reading operational|literal]
  build_gs_lists.py --library DIR --std-library DIR --copy-hashes FILE --copy-hashes FILE --trees DIR
                    --src-lean DIR --attr-entries FILE --d15 FILE --out DIR [--prelude-reading …]

  --std-library    Std's layered dump over the Init dump (RECORDS.md section 3; design ecp-e0r2-stddesign D5):
                   Std's rows come from its `constant` table and its declaration ranges from its `decl_range`
                   table, exactly as Init's from the Init dump; the classes from its tables as for Init. The
                   `.ilean` route and --std-consts are then not inputs (--lean-lib and --std-consts not needed).
                   declarations.tsv gets three columns: `copy` (`export` or `constant_copy`: where the row's
                   module's own copy is, RECORDS.md 4.1), `env_copy` (1 when that copy is the one the canonical
                   environment `Init, Std` resolves) and `copies_differ` (1 when the copies of the name, in both
                   libraries, differ by full structural hash).
  --copy-hashes    check_const_hash.py --hash-rows-out of the Init dump, then of the Std dump (private level,
                   with --copies): the full hash of every export constant and every constant_copy row

  --library        the Init dump of E0 part 1b (Init.ndjson, Init.extra.ndjson, tables.private/)
  --trees          the G-S trees of part 1h (<module path>.jsonl.gz, goldparse v3 output)
  --src-lean       Lean's source root (src/lean): the module list is the .lean files below Init/ and Std/
                   plus the umbrella files Init.lean and Std.lean
  --lean-lib       the toolchain's lib/lean (the .ilean files give Std declaration positions)
  --std-consts     the constants of every Std module, written by olean_reader.py (module, pos, name, kind,
                   excluded, first); the same format is checked against the library dump for Init
  --d15            d15_oos.tsv (the out-of-scope modules, builtin command kinds and tokens named by plan D15)
  --attr-entries   the extern / implemented_by entries of every module, written by olean_reader.py --attr-out
                   (real Lean's `externAttr` and `implementedByAttr` data; the exclusion reasons `extern` and
                   `implemented-by` come from it, the source reading is only a cross-check)
  --out            output directory

Outputs: modules.tsv, declarations.tsv, exclusions.tsv, notes.tsv, facts.json (see README of this dir).

Reasons a declaration is not measurable (every one a counted, named outcome; a declaration can have several):
  duplicate-copy is NOT a reason (reported apart); the reasons are
  prelude              the module is a prelude bootstrap module (see --prelude-reading)
  unsafe               the constant is `isUnsafe` (dump: excluded isUnsafe)
  unsafe-rec           the constant is a partial definition, the compiler's unsafe-rec auxiliary (dump: excluded
                       `partial`; the same 531 names as `Compiler.isUnsafeRecName?`, gate G-4 of check_dump.py)
  extern               the declaration carries `@[extern]` (declaration attrs, or an `attribute [extern ..]` command)
  implemented-by       the declaration carries `@[implemented_by]` (same two routes)
  macro-lean-code      the command is a `macro`/`macro_rules` with a right-hand side that is Lean code (D15, D6)
  exec-lean-code       the command is `initialize`/`builtin_initialize`/`#eval`/`run_cmd`/`elab`/`elab_rules`
  oos-tactic           the command uses a tactic of a D15 module (grind, bv_decide, exact?, mvcgen, ...)
                       or `decide +native` or `native_decide`
Status, not a reason (gatekeeper GK-23, orchestrator D-3):
  grind-attribute      the command carries a `grind` attribute (`@[grind ..]`, `attribute [grind ..]`) or is a
                       `grind_pattern` command: elaborating it runs the Grind attribute handler, a Lean module
                       D15 does not port.  The declaration is measured (the attribute is not part of the compared
                       type, value and universe parameters); declarations.tsv carries the flag in its own column
                       `grind_attribute`, so both counts come from one list: measurable rows, and measurable rows
                       whose grind_attribute is 0.
The readings (GK-23; recorded in facts.json `readings`): prelude operational (default of --prelude-reading),
exclusion per command (a reason excludes the declarations of its command, never a whole module), grind attribute
as a status column.
Attribution of a constant to its source command is by declaration range (the library's decl_range table, or
the .ilean definition for Std without --std-library), then by name prefix; unattributed constants are a counted
outcome.
"""
import argparse
import bisect
import collections
import csv
import json
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from gs_common import (NamePool, jsonl, name_key, key_parts, dotted, read_tree, node_kinds, sexp, walk,  # noqa: E402
                       sha256_file)

REASONS = ["prelude", "unsafe", "unsafe-rec", "extern", "implemented-by", "macro-lean-code",
           "exec-lean-code", "oos-tactic"]
GRIND_STATUS = "grind-attribute"
READINGS = {"prelude": None, "exclusion": "per-command", "grind_attribute": "status column"}
EXEC_COMMAND_KINDS = {"Lean.Parser.Command.initialize", "Lean.Parser.Command.eval",
                      "Lean.Parser.Command.evalBang", "Lean.Parser.Command.runCmd",
                      "Lean.Parser.Command.runElab", "Lean.Parser.Command.runMeta",
                      "Lean.Parser.Command.elab", "Lean.Parser.Command.elab_rules"}
MACRO_COMMAND_KINDS = {"Lean.Parser.Command.macro", "Lean.Parser.Command.macro_rules"}
_ATOM = re.compile(r'"((?:[^"\\]|\\.)*)"')


def die(msg):
    sys.stderr.write("build_gs_lists: " + msg + "\n")
    sys.exit(2)


# ------------------------------------------------------------------ module lists
def source_modules(src_lean):
    """All module names of Init and Std from the source tree: [(parts, source, is_umbrella)]."""
    out = []
    for top in ("Init", "Std"):
        out.append(([top], top.lower(), True))
        base = os.path.join(src_lean, top)
        for dp, _dn, fns in os.walk(base):
            for fn in fns:
                if fn.endswith(".lean"):
                    rel = os.path.relpath(os.path.join(dp, fn), src_lean)[:-5]
                    out.append((rel.split(os.sep), top.lower(), False))
    out.sort(key=lambda m: m[0])
    return out


# ------------------------------------------------------------------ constants
def read_init_constants(lib, pool):
    """Rows of the Init dump: module key -> list of rows in `pos` order, plus decl positions."""
    t = os.path.join(lib, "tables.private")
    modules = {r["idx"]: pool.key(r["module"]) for r in jsonl(os.path.join(t, "module.jsonl"))}
    cls_tables = {}
    for tab, label in (("aux_recursor", "aux-recursor"), ("no_confusion", "no-confusion"),
                       ("matcher", "matcher"), ("projection_fn", "projection")):
        s = set()
        for r in jsonl(os.path.join(t, tab + ".jsonl")):
            s.add((r["module"], r["name"]))
        cls_tables[label] = s
    inst = set()
    for r in jsonl(os.path.join(t, "instance.jsonl")):
        inst.add((r["module"], r["globalName"]))
    rows = collections.defaultdict(list)
    for r in jsonl(os.path.join(t, "constant.jsonl")):
        mk = pool.key(r["module"])
        cls = r["kind"]
        for label, s in cls_tables.items():
            if (r["module"], r["name"]) in s:
                cls = label
                break
        else:
            if (r["module"], r["name"]) in inst:
                cls = "instance"
        rows[mk].append({"pos": r["pos"], "name": pool.key(r["name"]), "kind": r["kind"], "cls": cls,
                         "first": bool(r["first"]), "excluded": r["excluded"]})
    ranges = collections.defaultdict(dict)
    for r in jsonl(os.path.join(t, "decl_range.jsonl")):
        ranges[pool.key(r["module"])][pool.key(r["name"])] = r["selectionRange"]["pos"]["line"]
    return rows, ranges, modules


def read_std_constants(path):
    rows = collections.defaultdict(list)
    with open(path, encoding="utf-8") as fh:
        rd = csv.DictReader(fh, delimiter="\t")
        for r in rd:
            rows[name_key(r["module"].split("."))].append({"pos": int(r["pos"]), "name": r["name"], "kind": r["kind"],
                                      "cls": r["kind"], "first": r["first"] == "1",
                                      "excluded": None if r["excluded"] == "" else r["excluded"]})
    return rows


class Copies:
    """The three copy columns of declarations.tsv (--std-library). Libraries in order (Init, Std): a row's copy is
    its `constant_copy` row when it has one (every row of a name with rows in several modules of the library),
    else the library's export record. The canonical environment resolves a name to the copy of the highest
    library with an `envCopy` row (a dump's `envCopy`: equal to what its own environment resolves), else to the
    export record that holds the name; `env_copy` is 1 when the row's copy has that constant's full hash."""

    def __init__(self):
        self.copy_rows = {}         # (library, module key, pos) -> (envCopy, hash)
        self.env_lib = {}           # name key -> highest library index with an envCopy row
        self.export_hash = {}       # (library, name key) -> hash
        self.hashes_by_name = collections.defaultdict(set)
        self.env_copy_hash = {}     # (library, name key) -> hash of its envCopy rows

    def env_hash(self, nm):
        """The full hash of the constant the canonical environment resolves `nm` to."""
        top = self.env_lib.get(nm)
        if top is not None:
            return self.env_copy_hash[(top, nm)]
        return self.export_hash.get((0, nm)) or self.export_hash.get((1, nm))

    def columns(self, src, mk, pos, nm):
        lib = 0 if src == "init" else 1
        cr = self.copy_rows.get((lib, mk, pos))
        if cr is not None:
            copy, h = "constant_copy", cr[1]
        else:
            copy, h = "export", self.export_hash.get((lib, nm))
        # `envCopy` of a dump compares with its own library's environment; the canonical one is `Init, Std`
        env = h == self.env_hash(nm)
        differ = len(self.hashes_by_name.get(nm, ())) > 1
        return (copy, 1 if env else 0, 1 if differ else 0)


def read_copies(libs, hash_files):
    """libs: [(dump dir, NamePool)] (Init, Std); hash_files: check_const_hash.py --hash-rows-out of each."""
    c = Copies()
    rows_of = collections.defaultdict(list)
    for lib, (d, pool) in enumerate(libs):
        for r in jsonl(os.path.join(d, "tables.private", "constant_copy.jsonl")):
            nm = pool.key(r["name"])
            rows_of[(lib, pool.key(r["module"]), r["pos"])] = (bool(r["envCopy"]), nm)
            if r["envCopy"]:
                c.env_lib[nm] = max(lib, c.env_lib.get(nm, lib))
    for lib, path in enumerate(hash_files):
        with open(path, encoding="utf-8") as fh:
            for line in fh:
                p = line.rstrip("\n").split("\t")
                h = tuple(p[4:9])
                if p[0] == "export":
                    c.export_hash[(lib, p[3])] = h
                else:
                    key = (lib, p[1], int(p[2]))
                    if key not in rows_of or rows_of[key][1] != p[3]:
                        raise SystemExit(f"{path}: copy row {key} {p[3]} is not a constant_copy row of the dump")
                    c.copy_rows[key] = (rows_of[key][0], h)
                    c.hashes_by_name[p[3]].add(h)
                    if rows_of[key][0]:
                        c.env_copy_hash[(lib, p[3])] = h
    if len(c.copy_rows) != len(rows_of):
        raise SystemExit(f"--copy-hashes: {len(c.copy_rows)} copy rows hashed, the dumps have {len(rows_of)}")
    # a name with copies in one library and the other library's export record: that record is a copy too
    for nm in list(c.hashes_by_name):
        for lib in (0, 1):
            h = c.export_hash.get((lib, nm))
            if h is not None:
                c.hashes_by_name[nm].add(h)
    return c


def ilean_name_key(dotted_name):
    comps = [int(c) if c.isdigit() else c for c in dotted_name.split(".")]
    return name_key(comps)


def ilean_lines(lean_lib, module_parts):
    """name key -> 1-based line of the definition (the .ilean `definition` is 0-based). Source: Lean's
    `Lean.Server.Ilean` (`references`: alternating [kind, module, name] keys and RefInfo)."""
    p = os.path.join(lean_lib, *module_parts) + ".ilean"
    out = {}
    if not os.path.exists(p):
        return out
    mod = ".".join(module_parts)
    with open(p, encoding="utf-8") as fh:
        d = json.load(fh)
    refs = d["references"]
    for key, info in zip(refs[0::2], refs[1::2]):
        kind, m, nm = key
        if kind != 0 or m != mod or not info.get("definition"):
            continue
        out.setdefault(ilean_name_key(nm), info["definition"][0] + 1)
    return out


# ------------------------------------------------------------------ command analysis
def strings_of(tree):
    return [m.group(1) for m in _ATOM.finditer(tree)]


def has_code_antiquot(node):
    """An antiquotation that splices the result of Lean code (`$(f x)`) rather than a pattern variable
    (`$x`, `$x:term`, `$x*`, `tk%$t`): a node whose kind ends in `antiquot` and that has a child node other
    than the type annotation (`antiquotName`)."""
    for n in walk(node):
        if isinstance(n[0], str) and n[0].endswith("antiquot"):
            for ch in n[1:]:
                if isinstance(ch, list) and isinstance(ch[0], str) and "antiquotName" not in ch[0]:
                    return True
    return False


def macro_rhs_nodes(tree):
    """The right-hand sides of the macro command itself (`macro_rules` alternatives, or the `macroRhs`), or
    None when the tree has no macro command.  Only the command's own alternatives count: `match` alternatives
    inside a quotation are part of the produced syntax."""
    cmd = None
    for n in walk(sexp(tree)):
        if n[0] in MACRO_COMMAND_KINDS:
            cmd = n
            break
    if cmd is None:
        return None
    rhs = []
    if cmd[0] == "Lean.Parser.Command.macro_rules":
        for ch in cmd[1:]:
            if isinstance(ch, list) and ch[0] == "Lean.Parser.Term.matchAlts":
                group = ch[1]  # the alternatives are one `[ ... ]` group
                for alt in group[1:]:
                    if isinstance(alt, list) and alt[0] == "Lean.Parser.Term.matchAlt":
                        kids = alt[1:]
                        for i, k in enumerate(kids):
                            if k == '"=>"' and i + 1 < len(kids):
                                rhs.append(kids[i + 1])
    else:
        for ch in cmd[1:]:
            if isinstance(ch, list) and ch[0] == "Lean.Parser.Command.macroTail":
                for g in ch[1:]:
                    if isinstance(g, list) and g[0] == "Lean.Parser.Command.macroRhs" and len(g) > 1:
                        rhs.append(g[1])
    return rhs


def macro_is_program(tree):
    """Decided from the tree, never from a name: a macro/macro_rules is a template when every right-hand side
    of the macro command itself is a syntax quotation (node kind ending in `.quot`) whose antiquotations only
    splice pattern variables (a token antiquotation `tk%$t` splices a position, not code)."""
    rhs = macro_rhs_nodes(tree)
    if not rhs:
        return True
    for r in rhs:
        if not (isinstance(r, list) and isinstance(r[0], str) and r[0].endswith(".quot")):
            return True
        if has_code_antiquot(r):
            return True
    return False


def attr_targets(tree):
    """(attribute names, target identifiers) of an `attribute [..] x y` command."""
    t = sexp(tree)
    names, targets = set(), []
    for n in walk(t):
        if n[0] == "Lean.Parser.Attr.extern":
            names.add("extern")
        elif n[0] == "Lean.Parser.Attr.simple" and len(n) > 1 and n[1] == "implemented_by":
            names.add("implemented_by")
    # targets: the last child list of the command node
    root = t
    if isinstance(root, list) and root[0] == "Lean.Parser.Command.attribute":
        last = root[-1]
        if isinstance(last, list) and last[0] is None:
            for x in last[1:]:
                if isinstance(x, str):
                    targets.append(x)
    return names, targets


def is_quot(kind):
    return re.search(r"(^|\.)quot[A-Za-z]*$", kind) is not None


def tactic_tokens(tree, tokens):
    """The D15 tokens that occur as a direct atom child of a tactic node (a node whose kind contains
    `Tactic`); an atom of an attribute (`@[grind]`) or of a term is not a tactic."""
    if not any(('"' + t + '"') in tree for t in tokens):
        return set()
    found = set()
    stack = [sexp(tree)]
    while stack:
        n = stack.pop()
        if not isinstance(n, list):
            continue
        if isinstance(n[0], str):
            if is_quot(n[0]):
                continue  # a quotation defines or builds syntax, it does not run the tactic
            if "Tactic" in n[0] and "Attr" not in n[0]:
                for ch in n[1:]:
                    if isinstance(ch, str) and ch.startswith('"') and ch[1:-1] in tokens:
                        found.add(ch[1:-1])
        stack.extend(n[1:])
    return found


def kinds_outside_quotations(tree):
    """Node kinds of a tree, not counting anything inside a syntax quotation (a node kind ending in `.quot`):
    a macro that DEFINES a grind tactic quotes its kinds, it does not use the tactic."""
    out = set()
    stack = [sexp(tree)]
    while stack:
        n = stack.pop()
        if isinstance(n, list):
            if isinstance(n[0], str):
                if is_quot(n[0]):
                    continue
                out.add(n[0])
            stack.extend(n[1:])
    return out


def analyze_commands(cmds, oos_kinds, oos_tokens, gattr_kinds):
    """One record per command: line span, reasons, info flags."""
    out = []
    for c in cmds:
        tree = c["tree"]
        kinds = node_kinds(tree)
        reasons = set()
        info = set()
        decl_attr_extern = decl_attr_ib = False
        n_extern = n_ib = 0
        for d in c["decls"]:
            for a in d["attrs"]:
                if a["attr_kind"] == "Lean.Parser.Attr.extern":
                    decl_attr_extern = True
                    n_extern += 1
                elif a["attr_kind"] == "Lean.Parser.Attr.simple" and a["name"] == "implemented_by":
                    decl_attr_ib = True
                    n_ib += 1
            if "unsafe" in d["modifiers"]:
                info.add("modifier-unsafe")
        if decl_attr_extern:
            info.add("source-extern")
        if decl_attr_ib:
            info.add("source-implemented-by")
        if c["kind"] in MACRO_COMMAND_KINDS or "Lean.Parser.Command.macro" in kinds \
                or "Lean.Parser.Command.macro_rules" in kinds:
            if macro_is_program(tree):
                reasons.add("macro-lean-code")
                info.add("macro-program")
            else:
                info.add("macro-template")
        if kinds & EXEC_COMMAND_KINDS:
            reasons.add("exec-lean-code")
        hit_kinds = kinds & oos_kinds
        if hit_kinds:
            hit_kinds = kinds_outside_quotations(tree) & oos_kinds
        hit_tokens = tactic_tokens(tree, oos_tokens)
        native = False
        if "Lean.Parser.Tactic.decide" in kinds and re.search(r'posConfigItem "\+" native', tree):
            native = True
        hit_g = kinds & gattr_kinds
        if hit_g:
            hit_g = kinds_outside_quotations(tree) & gattr_kinds
        if hit_g:
            reasons.add("grind-attribute")
            info.add("grind-attribute")
        if hit_kinds or hit_tokens or native:
            reasons.add("oos-tactic")
        if hit_kinds:
            info.add("oos-kind")
        if hit_tokens:
            info.add("oos-token")
        derived_tokens = hit_tokens & {"grind", "grind?", "mvcgen", "bv_decide", "bv_decide?",
                                       "bv_normalize", "bv_check"}
        if bool(hit_kinds) != bool(derived_tokens):
            info.add("oos-kind-token-disagree")
        out.append({"i": c["i"], "line": c["line"], "end_line": c["end_line"], "ns": c["ns"],
                    "kind": c["kind"], "reasons": reasons, "info": info, "n_extern": n_extern, "n_ib": n_ib,
                    "oos_kinds": sorted(hit_kinds), "oos_tokens": sorted(hit_tokens),
                    "attr_cmd": c["kind"] == "Lean.Parser.Command.attribute",
                    "tree": tree if c["kind"] == "Lean.Parser.Command.attribute" else None,
                    "decl_names": [d["name"] for d in c["decls"]]})
    return out


def read_d15(path):
    mod_prefixes, tokens, builtin_kinds = [], set(), []
    with open(path, encoding="utf-8") as fh:
        for r in csv.DictReader(fh, delimiter="\t"):
            if r["kind"] == "module_prefix":
                mod_prefixes.append(r["item"])
            elif r["kind"] == "token":
                tokens.add(r["item"])
            elif r["kind"] == "builtin_kind":
                builtin_kinds.append(r["item"])
    return mod_prefixes, tokens, builtin_kinds


def derive_oos_kinds(mod_prefixes, rows_by_module, all_tree_kinds, prefixes=("Lean.Parser.Tactic", "Std.Tactic")):
    """Syntax-kind constants (names under `prefixes`) defined in the D15 modules, kept when a tree uses them
    as a node kind."""
    kinds = set()
    for mk, rows in rows_by_module.items():
        mod = dotted(key_parts(mk))
        if not any(mod == p or mod.startswith(p + ".") for p in mod_prefixes):
            continue
        for r in rows:
            nm = dotted(key_parts(r["name"]))
            if nm.startswith(prefixes) and nm in all_tree_kinds:
                kinds.add(nm)
    return kinds


def norm_kind(k):
    return k.replace("«", "").replace("»", "")


def chain(nm):
    """Name prefixes to try, longest first: [(prefix parts, depth, route)].  A private name
    `_private.<module>.0.<public>` is tried as itself and then as its public name: the library's decl_range
    table keys 13,594 of the 17,046 private Init constants by the public name (measured)."""
    out = [(nm[:len(nm) - d], d, "") for d in range(len(nm))]
    if nm and nm[0] == "_private":
        for i, x in enumerate(nm):
            if isinstance(x, int):
                pub = nm[i + 1:]
                out += [(pub[:len(pub) - d], d, "+private") for d in range(len(pub))]
                break
    return out


def public_key_of(nm):
    if nm and nm[0] == "_private":
        for i, x in enumerate(nm):
            if isinstance(x, int):
                return name_key(nm[i + 1:])
    return None


# ------------------------------------------------------------------ main
def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    for a in ("library", "trees", "src-lean", "attr-entries", "d15", "out"):
        ap.add_argument("--" + a, required=True)
    for a in ("lean-lib", "std-consts", "std-library"):
        ap.add_argument("--" + a)
    ap.add_argument("--copy-hashes", action="append", default=[])
    ap.add_argument("--prelude-reading", choices=["operational", "literal"], default="operational")
    args = ap.parse_args()
    if args.std_library:
        if len(args.copy_hashes) != 2:
            ap.error("--std-library needs --copy-hashes twice (the Init dump's, then the Std dump's)")
    elif not (args.std_consts and args.lean_lib) or args.copy_hashes:
        ap.error("without --std-library: --std-consts and --lean-lib, and no --copy-hashes")
    os.makedirs(args.out, exist_ok=True)

    pool = NamePool()
    pool.read(os.path.join(args.library, "Init.ndjson"))
    pool.read(os.path.join(args.library, "Init.extra.ndjson"))
    init_rows, init_ranges, _ = read_init_constants(args.library, pool)
    copies = None
    if args.std_library:
        spool = NamePool()
        spool.read(os.path.join(args.std_library, "Std.ndjson"))
        spool.read(os.path.join(args.std_library, "Std.extra.ndjson"))
        std_rows, std_ranges, _ = read_init_constants(args.std_library, spool)
        copies = read_copies([(args.library, pool), (args.std_library, spool)], args.copy_hashes)
    else:
        std_rows = read_std_constants(args.std_consts)
        std_ranges = None
    rows_by_module = dict(init_rows)
    rows_by_module.update(std_rows)
    all_keys = set()
    for rs in rows_by_module.values():
        for r in rs:
            all_keys.add(r["name"])
            pk = public_key_of(key_parts(r["name"]))
            if pk:
                all_keys.add(pk)

    mods = source_modules(args.src_lean)
    mod_prefixes, oos_tokens, builtin_gattr = read_d15(args.d15)
    attr_target_reasons = collections.defaultdict(set)
    entries_by_module = collections.defaultdict(collections.Counter)
    with open(args.attr_entries, encoding="utf-8") as fh:
        for r in csv.DictReader(fh, delimiter="\t"):
            rs = "extern" if r["extension"] == "Lean.externAttr" else "implemented-by"
            attr_target_reasons[r["name"]].add(rs)
            entries_by_module[name_key(r["module"].split("."))][rs] += 1

    # pass 0: every tree command kind set is needed to intersect the D15 kind constants with tree kinds.
    trees = {}
    all_tree_kinds = set()
    mod_headers = {}
    for parts, src, umb in mods:
        mk = name_key(parts)
        tr = read_tree(args.trees, parts)
        trees[mk] = tr
        if tr:
            mod_headers[mk] = tr[0]
            for c in tr[1]:
                all_tree_kinds |= {norm_kind(k) for k in node_kinds(c["tree"])}
    oos_kinds_dotted = derive_oos_kinds(mod_prefixes, rows_by_module, all_tree_kinds)
    gattr_dotted = derive_oos_kinds(mod_prefixes, rows_by_module, all_tree_kinds,
                                    ("Lean.Parser.Attr.grind", "Lean.Parser.Command.grind", "Lean.Parser.Attr.lia",
                                     "Lean.Parser.Command.initGrind"))
    # tree kinds are compared after removing the «» quoting
    oos_kinds = set()
    for tk in all_tree_kinds:
        if tk in oos_kinds_dotted:
            oos_kinds.add(tk)
    # analyze commands again with the raw kind spelling (node_kinds keeps «»): map via norm
    raw_oos = set()
    for mk, tr in trees.items():
        if tr:
            for c in tr[1]:
                for k in node_kinds(c["tree"]):
                    if norm_kind(k) in oos_kinds:
                        raw_oos.add(k)

    for bk in builtin_gattr:
        if bk not in all_tree_kinds:
            die(f"D15 builtin kind {bk} occurs in no tree")
        gattr_dotted.add(bk)
    raw_gattr = set()
    for mk, tr in trees.items():
        if tr:
            for c in tr[1]:
                for k in node_kinds(c["tree"]):
                    if norm_kind(k) in gattr_dotted:
                        raw_gattr.add(k)

    # per module command analysis
    analysis = {}
    extern_source = {}
    unresolved_attr = 0
    inst_tally = collections.defaultdict(lambda: [0, 0])
    attr_cmd_count = collections.Counter()
    for mk, tr in trees.items():
        if not tr:
            continue
        an = analyze_commands(tr[1], raw_oos, oos_tokens, raw_gattr)
        analysis[mk] = an
        src_ = "init" if key_parts(mk)[0] == "Init" else "std"
        inst_extern = sum(a["n_extern"] for a in an)
        inst_ib = sum(a["n_ib"] for a in an)
        for a in an:
            if a["attr_cmd"]:
                names, targets = attr_targets(a["tree"])
                for nm in names:
                    attr_cmd_count[nm.replace("_", "-")] += 1
                    for tgt in targets:
                        if nm == "extern":
                            inst_extern += 1
                        else:
                            inst_ib += 1
                        parts = tgt.split(".")
                        nsp = a["ns"].split(".") if a["ns"] else []
                        found = None
                        for cut in range(len(nsp), -1, -1):
                            cand = name_key(nsp[:cut] + parts)
                            if cand in all_keys:
                                found = cand
                                break
                        if found is None:
                            unresolved_attr += 1
        extern_source[mk] = inst_extern
        inst_tally[(src_, "extern")][0] += inst_extern
        inst_tally[(src_, "extern")][1] += 1 if inst_extern else 0
        inst_tally[(src_, "implemented-by")][0] += inst_ib
        inst_tally[(src_, "implemented-by")][1] += 1 if inst_ib else 0

    # prelude reading
    def prelude_module(mk):
        h = mod_headers.get(mk)
        if not h:
            return False
        has_prelude = "Lean.Parser.Module.prelude" in h["header_tree"]
        if args.prelude_reading == "literal":
            return has_prelude
        return has_prelude and len(h["imports"]) == 0

    ranges_all = {}
    owner = {}
    for parts, src, umb in mods:
        mk = name_key(parts)
        if src == "init":
            ranges_all[mk] = init_ranges.get(mk, {})
        elif std_ranges is not None:
            ranges_all[mk] = std_ranges.get(mk, {})
        else:
            ranges_all[mk] = ilean_lines(args.lean_lib, parts)
        for r in rows_by_module.get(mk, []):
            if r["first"]:
                owner[r["name"]] = mk
                pk = public_key_of(key_parts(r["name"]))
                if pk:
                    owner.setdefault(pk, mk)

    def command_of(mk2, line):
        an2 = analysis.get(mk2, [])
        if not an2:
            return None
        j = bisect.bisect_right([a["line"] for a in an2], line) - 1
        if j >= 0 and an2[j]["line"] <= line <= an2[j]["end_line"]:
            return an2[j]
        return None

    mod_out, decl_out, macro_rows = [], [], []
    reason_any = collections.Counter()
    reason_first = collections.Counter()
    notes = collections.Counter()
    per_corpus = collections.defaultdict(collections.Counter)
    unsafe_flag_vs_modifier = collections.Counter()
    for parts, src, umb in mods:
        mk = name_key(parts)
        mdotted = dotted(parts)
        rows = sorted(rows_by_module.get(mk, []), key=lambda r: r["pos"])
        h = mod_headers.get(mk)
        an = analysis.get(mk, [])
        starts = [a["line"] for a in an]
        ranges = ranges_all[mk]
        is_prelude = prelude_module(mk)
        n_meas = n_meas_distinct = 0
        for r in rows:
            nm = key_parts(r["name"])
            line = None
            attribution = "none"
            if ranges:
                for pre, d, route in chain(nm):
                    k = name_key(pre)
                    if k in ranges:
                        line = ranges[k]
                        attribution = ("decl-range" if d == 0 else f"prefix:{d}") + route
                        break
            cmd = None
            if line is not None and an:
                j = bisect.bisect_right(starts, line) - 1
                if j >= 0 and an[j]["line"] <= line <= an[j]["end_line"]:
                    cmd = an[j]
                else:
                    attribution = "outside-command"
            if attribution == "none" and an:
                # the prefix may be a constant of another module (a realised auxiliary constant): its own
                # module and command decide the command-level reasons
                for pre, d, route in chain(nm):
                    pk = name_key(pre)
                    if d >= 1 and pk in all_keys:
                        attribution = "cross-module"
                        m2 = owner.get(pk)
                        if m2 and m2 != mk:
                            rng2 = ranges_all.get(m2) or {}
                            for pre2, d2, route2 in chain(pre):
                                if name_key(pre2) in rng2:
                                    cmd2 = command_of(m2, rng2[name_key(pre2)])
                                    if cmd2 is not None:
                                        cmd = cmd2
                                        attribution = "cross-module+command"
                                    break
                        break
            reasons = set()
            if is_prelude:
                reasons.add("prelude")
            if r["excluded"]:
                if "isUnsafe" in r["excluded"]:
                    reasons.add("unsafe")
                if "partial" in r["excluded"]:
                    reasons.add("unsafe-rec")
            if cmd:
                reasons |= cmd["reasons"]
                if "modifier-unsafe" in cmd["info"]:
                    unsafe_flag_vs_modifier["cmd-unsafe-modifier-constants"] += 1
                    if "unsafe" in reasons:
                        unsafe_flag_vs_modifier["flagged-too"] += 1
            for pre, d, route in chain(nm):
                tr_ = attr_target_reasons.get(name_key(pre))
                if tr_:
                    reasons |= tr_
                    break
            grind = GRIND_STATUS in reasons
            reasons.discard(GRIND_STATUS)
            ordered = [x for x in REASONS if x in reasons]
            measurable = not ordered
            for x in ordered:
                reason_any[(src, x)] += 1
            if ordered:
                reason_first[(src, ordered[0])] += 1
            per_corpus[src]["rows"] += 1
            if r["first"]:
                per_corpus[src]["first_rows"] += 1
            else:
                per_corpus[src]["duplicate_copy_rows"] += 1
            per_corpus[src]["attr_" + attribution.split(":")[0].replace("+private", "")] += 1
            if "+private" in attribution:
                per_corpus[src]["attr_via_private_public_name"] += 1
            if measurable:
                per_corpus[src]["measurable_rows"] += 1
                if r["first"]:
                    per_corpus[src]["measurable_first_rows"] += 1
                n_meas += 1
                n_meas_distinct += 1 if r["first"] else 0
            if grind:
                per_corpus[src]["grind_attribute_rows"] += 1
                if measurable:
                    per_corpus[src]["measurable_rows_with_grind_attribute"] += 1
            elif measurable:
                per_corpus[src]["measurable_rows_without_grind_attribute"] += 1
            row_out = (mdotted, r["pos"], r["name"], r["kind"], r["cls"], 1 if r["first"] else 0,
                       attribution, ",".join(ordered), 1 if grind else 0, 1 if measurable else 0)
            if copies is not None:
                row_out += copies.columns(src, mk, r["pos"], r["name"])
                per_corpus[src]["copy_" + row_out[10]] += 1
                if row_out[11] == 0:
                    per_corpus[src]["rows_whose_copy_is_not_the_environments"] += 1
                if row_out[12] == 1:
                    per_corpus[src]["rows_of_names_whose_copies_differ"] += 1
            decl_out.append(row_out)
        for a in an:
            for cl in ("macro-program", "macro-template"):
                if cl in a["info"]:
                    macro_rows.append((mdotted, a["i"], a["kind"], cl.split("-")[1]))
        # informational flags (counted, never reasons)
        for a in an:
            for inf in a["info"]:
                notes[(src, "command:" + inf)] += 1
        for a in an:
            if "oos-kind-token-disagree" in a["info"]:
                notes[(src, "oos-kind-token-disagree")] += 1
        mod_out.append((mdotted, src, 1 if umb else 0,
                        "" if not h else (1 if "Lean.Parser.Module.prelude" in h["header_tree"] else 0),
                        "" if not h else (1 if h["is_module"] else 0),
                        "" if not h else len(h["imports"]),
                        1 if h else 0, len(an), len(rows), 1 if is_prelude else 0, n_meas, n_meas_distinct))

    # notes from trees: bootstrap options and attributes that are not ported (informational)
    boot = collections.Counter()
    attr_not_ported = collections.Counter()
    for mk, tr in trees.items():
        if not tr:
            continue
        src = "init" if key_parts(mk)[0] == "Init" else "std"
        for c in tr[1]:
            for m in re.finditer(r"bootstrap\.[A-Za-z_.]+", c["tree"]):
                boot[(src, m.group(0))] += 1
            for d in c["decls"]:
                for a in d["attrs"]:
                    if a["attr_kind"].startswith("Lean.Parser.Attr.grind"):
                        attr_not_ported[(src, "attr:grind")] += 1

    def w(name, header, rows):
        with open(os.path.join(args.out, name), "w", encoding="utf-8", newline="\n") as fh:
            fh.write("\t".join(header) + "\n")
            for r in rows:
                fh.write("\t".join(str(x) for x in r) + "\n")

    decl_out.sort(key=lambda r: (r[0].encode("utf-8"), r[1]))
    mod_out.sort(key=lambda r: r[0].encode("utf-8"))
    w("modules.tsv", ["module", "corpus", "umbrella", "header_prelude", "header_module", "imports",
                      "tree", "commands", "constants", "prelude_excluded", "measurable_rows",
                      "measurable_distinct"], mod_out)
    w("declarations.tsv", ["module", "pos", "name", "kind", "class", "first", "attribution", "reasons",
                           "grind_attribute", "measurable"]
      + (["copy", "env_copy", "copies_differ"] if copies is not None else []), decl_out)
    ex_rows = []
    for src in ("init", "std"):
        for rs in REASONS:
            ex_rows.append((src, rs, reason_first[(src, rs)], reason_any[(src, rs)]))
    w("macro_commands.tsv", ["module", "cmd", "kind", "class"], sorted(macro_rows, key=lambda r: (r[0].encode(), r[1])))
    w("exclusions.tsv", ["corpus", "reason", "rows_by_first_reason", "rows_with_reason"], ex_rows)
    note_rows = [(k[0], k[1], v) for k, v in sorted(notes.items())]
    note_rows += [(k[0], "set_option/bootstrap:" + k[1], v) for k, v in sorted(boot.items())]
    note_rows += [(k[0], k[1], v) for k, v in sorted(attr_not_ported.items())]
    note_rows += [("all", "attribute-command:" + k, v) for k, v in sorted(attr_cmd_count.items())]
    note_rows += [("all", "attribute-command-target-unresolved", unresolved_attr)]
    diff_mods = [(dotted(key_parts(mk)), extern_source.get(mk, 0), entries_by_module[mk]["extern"])
                 for mk in sorted(set(extern_source) | set(entries_by_module))
                 if extern_source.get(mk, 0) != entries_by_module[mk]["extern"]]
    note_rows.append(("all", "extern-modules-where-source-count-differs-from-entries", len(diff_mods)))
    for m_, sc_, en_ in diff_mods:
        note_rows.append(("all", f"extern-diff:{m_}:source={sc_}:entries={en_}", sc_ - en_))
    for sc in ("init", "std"):
        for rs in ("extern", "implemented-by"):
            tot = sum(v[rs] for mk, v in entries_by_module.items()
                      if (key_parts(mk)[0] == "Init") == (sc == "init"))
            note_rows.append((sc, f"entries:{rs}", tot))
    for (sc, at), (ninst, nmod) in sorted(inst_tally.items()):
        note_rows.append((sc, f"source-attribute-instances:{at}", ninst))
        note_rows.append((sc, f"source-attribute-modules:{at}", nmod))
    for k, v in sorted(unsafe_flag_vs_modifier.items()):
        note_rows.append(("all", k, v))
    for kk in sorted(raw_oos):
        note_rows.append(("all", "oos-kind:" + kk, 1))
    for kk in sorted(raw_gattr):
        note_rows.append(("all", "grind-attribute-kind:" + kk, 1))
    w("notes.tsv", ["corpus", "note", "count"], note_rows)

    facts = {"prelude_reading": args.prelude_reading,
             "readings": dict(READINGS, prelude=args.prelude_reading),
             "per_corpus": {k: dict(sorted(v.items())) for k, v in sorted(per_corpus.items())},
             "modules": {s: sum(1 for m in mods if m[1] == s) for s in ("init", "std")},
             "modules_with_tree": {s: sum(1 for m in mods if m[1] == s and trees[name_key(m[0])]) for s in
                                   ("init", "std")},
             "oos_kinds": sorted(raw_oos), "grind_attribute_kinds": sorted(raw_gattr),
             "inputs": ({"std_consts_sha256": sha256_file(args.std_consts)} if not args.std_library else
                        {"std_manifest_sha256": sha256_file(os.path.join(args.std_library, "MANIFEST.tsv")),
                         "copy_hashes_sha256": [sha256_file(x) for x in args.copy_hashes]})
             | {"d15_sha256": sha256_file(args.d15),
                "init_ndjson_sha256": sha256_file(os.path.join(args.library, "Init.ndjson"))}}
    with open(os.path.join(args.out, "facts.json"), "w", encoding="utf-8", newline="\n") as fh:
        json.dump(facts, fh, indent=1, sort_keys=True, ensure_ascii=False)
        fh.write("\n")
    print(json.dumps(facts["per_corpus"], sort_keys=True))


if __name__ == "__main__":
    main()
