#!/usr/bin/env python3
"""check_table_values.py: the per-entry value gate of the library dump (gatekeeper GK-3).

Every record of every extension table the dump wrote at one level is compared, field by field and in
order per (table, module, extension), with the record the probe wrote through a second Lean route
(`libraryprobe values`, probe/LP/Values.lean: the module's `.olean` part read again from disk, the
entries taken from `ModuleData.entries`, each written by the probe's own serializer). The probe writes
a name as `{"N": [components]}` and an expression as `{"E": <full structural hash>}`; the dump writes
indices into its pools. This script reads the level's pools (export and extra file), rebuilds each
name's components and each expression's full structural hash (RECORDS.md section 10; the arithmetic
of `check_const_hash.py`), and compares the resolved values. The probe's own value types decide which
dump value is a name, an expression or a plain value, so no hand-written schema stands between them.

Also compared: the `module` table (index, `isModule`, imports) and the `constant` table (name and kind
by position) with the parts' module data; the state route of the probe (`state.<level>.jsonl`): the
namespace set through `Environment.getNamespaces` against the dumped `namespace` rows, and the
instances each namespace's activation adds against the dumped scoped `instance` rows.

Printed per table: rows compared, rows differing, the fields compared, and every dump field the probe
does not have (named with the reason). Tables that are not module entries are listed as not compared,
each with its reason and the gate that covers it.

usage: check_table_values.py DUMP_DIR VALUES_DIR LEVEL [--tables-dir DIR] [--report FILE]
  DUMP_DIR    the dump (<root>*.ndjson, tables.<level>/, root-module.txt)
  VALUES_DIR  the probe's values directory (values.<level>.jsonl, values.<level>.unread.tsv,
              state.<level>.jsonl)
  LEVEL       private | exported | server
  --tables-dir DIR  read the tables from DIR instead of DUMP_DIR/tables.<level> (planted faults)
  --base DUMP_DIR   (repeatable, lowest library first) DUMP_DIR is a layered dump over these bases
                    (RECORDS.md section 3) and VALUES_DIR the probe of the canonical environment
                    (`--base-root`): the records of the dump's own modules are compared (the probe's
                    records of base modules are counted, not compared: the base's own value gate and
                    G-1b cover them); a constant row's kind is resolved over the rows of every module
                    of the environment; the state route compares Lean's state with the bases' and the
                    dump's `namespace` and scoped `instance` rows together
exit 0 pass, 1 fail, 2 usage
"""
import collections
import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import dumpfiles  # noqa: E402

M = (1 << 64) - 1
P = 0x100000001b3

# Tables that are not entries of a module's extension: not compared here, with the reason and the gate
# that covers them.
NOT_COMPARED = {
    "visibility": "exported level only: derived by the dump from the private run's rows; gate G-2/G-3 "
                  "(check_dump.py) and gate G-2 of oxilean-library (the loader's derived constants)",
    "dangling": "derived from the export (references to constants the level does not load); gate G-2 "
                "(check_dump.py) counts and explains them",
    "option": "the options the dumping process registered, not module entries; gate G-1 option census "
              "(check_dump.py, the probe's linter-options.tsv and getOptionDecls)",
    "builtin_simproc": "the Lean binary's builtin simproc registry, not module entries",
    "builtin_simproc_decl": "the Lean binary's builtin simproc declarations, not module entries",
    "constant_copy": "a module's own copy of a constant held by several modules; gatekeeper GK-6 (2) "
                     "(the loader's realized-theorem check) and CONST-HASH",
}
# dump fields the probe's second route does not produce, with the reason
UNCOMPARED_FIELDS = {
    ("constant", "first"): "derived by the dump (the first module holding the name), checked by G-1/G-4",
    ("constant", "excluded"): "derived by the dump (its exclusion rule, RECORDS.md section 3), checked by "
                              "G-4 against the probe's excluded-unsafe.tsv",
}


def mix(h, x):
    h = ((h ^ x) * P) & M
    return h ^ (h >> 29)


def mixs(tag, xs):
    h = tag
    for x in xs:
        h = mix(h, x)
    return h


def hstr(s):
    h = 0xcbf29ce484222325
    for b in s.encode('utf-8'):
        h = ((h ^ b) * P) & M
    return h


BI = {"default": 0, "implicit": 1, "strictImplicit": 2, "instImplicit": 3}


class Pools:
    """Name components, name hashes, level hashes and full expression hashes of a level's pools
    (the export continued by the extra file, one index space)."""

    def __init__(self):
        self.comps = [()]
        self.nh = [1]
        self.lh = [11]
        self.eh = []

    def read(self, path, names_only=False):
        names, comps, levels, eh = self.nh, self.comps, self.lh, self.eh
        with open(path, encoding="utf-8") as f:
            for line in f:
                if line.startswith('{"in"'):
                    j = json.loads(line)
                    if j["in"] != len(names):
                        raise SystemExit(f"{path}: name index {j['in']} out of order")
                    if "str" in j:
                        p = j["str"]["pre"]; s = j["str"]["str"]
                        names.append(mixs(2, [names[p], hstr(s)])); comps.append(comps[p] + (s,))
                    else:
                        p = j["num"]["pre"]; k = j["num"]["i"]
                        names.append(mixs(3, [names[p], k & M])); comps.append(comps[p] + (k,))
                elif names_only:
                    continue
                elif line.startswith('{"il"'):
                    j = json.loads(line)
                    if j["il"] != len(levels):
                        raise SystemExit(f"{path}: level index {j['il']} out of order")
                    if "succ" in j: levels.append(mixs(12, [levels[j["succ"]]]))
                    elif "max" in j: x, y = j["max"]; levels.append(mixs(13, [levels[x], levels[y]]))
                    elif "imax" in j: x, y = j["imax"]; levels.append(mixs(14, [levels[x], levels[y]]))
                    elif "param" in j: levels.append(mixs(15, [names[j["param"]]]))
                    else: raise SystemExit(f"{path}: bad level {line[:200]}")
                elif '"ie":' in line:
                    j = json.loads(line)
                    if "ie" not in j:
                        continue
                    if j["ie"] != len(eh):
                        raise SystemExit(f"{path}: expr index {j['ie']} out of order")
                    eh.append(self.expr_hash(j))

    def name_of(self, d):
        """The components of name index `d` (None when it is not one)."""
        if not isinstance(d, int) or d < 0 or d >= len(self.comps):
            return None
        return self.comps[d]

    def expr_hash(self, j):
        e1, names, levels = self.eh, self.nh, self.lh
        if "bvar" in j:
            return mixs(21, [j["bvar"] & M])
        if "sort" in j:
            return mixs(22, [levels[j["sort"]]])
        if "const" in j:
            c = j["const"]
            return mixs(23, [names[c["name"]]] + [levels[u] for u in c["us"]])
        if "app" in j:
            c = j["app"]
            return mixs(24, [e1[c["fn"]], e1[c["arg"]]])
        if "lam" in j or "forallE" in j:
            tag, c = (25, j["lam"]) if "lam" in j else (26, j["forallE"])
            return mixs(tag, [names[c["name"]], e1[c["type"]], e1[c["body"]], BI[c["binderInfo"]]])
        if "letE" in j:
            c = j["letE"]
            return mixs(27, [names[c["name"]], e1[c["type"]], e1[c["value"]], e1[c["body"]],
                             1 if c["nondep"] else 0])
        if "natVal" in j:
            return mixs(28, [hstr(j["natVal"])])
        if "strVal" in j:
            return mixs(29, [hstr(j["strVal"])])
        if "mdata" in j:
            c = j["mdata"]
            k = mixs(40, [mixs(41, [hstr(kk), hstr(vv)]) for kk, vv in c["data"].items()])
            return mixs(30, [k, e1[c["expr"]]])
        if "proj" in j:
            c = j["proj"]
            return mixs(31, [names[c["typeName"]], c["idx"] & M, e1[c["struct"]]])
        raise SystemExit(f"bad expression record {json.dumps(j)[:200]}")


def hex16(x):
    return f"{x:016x}"


class Cmp:
    """Compares a probe value with a dump value; collects the dump fields the probe lacks."""

    def __init__(self, pools):
        self.pools = pools
        self.missing_in_probe = collections.Counter()
        self.missing_in_dump = collections.Counter()

    def name_of(self, d):
        return self.pools.name_of(d)

    def eq(self, p, d, table, path):
        if isinstance(p, dict) and len(p) == 1 and "N" in p:
            return self.name_of(d) == tuple(p["N"])
        if isinstance(p, dict) and len(p) == 1 and "E" in p:
            return isinstance(d, int) and 0 <= d < len(self.pools.eh) and hex16(self.pools.eh[d]) == p["E"]
        if isinstance(p, dict):
            if not isinstance(d, dict):
                return False
            ok = True
            for k, v in p.items():
                if k not in d:
                    self.missing_in_dump[(table, path + k)] += 1
                    ok = False
                elif not self.eq(v, d[k], table, path + k + "."):
                    ok = False
            for k in d:
                if k not in p:
                    self.missing_in_probe[(table, path + k)] += 1
            return ok
        if isinstance(p, list):
            return isinstance(d, list) and len(p) == len(d) and all(
                self.eq(a, b, table, path + "[]") for a, b in zip(p, d))
        return p == d


def group_key(table, rec, resolve):
    """(table, module, extension discriminator) of a record; `resolve` maps a name value to components."""
    disc = None
    if table == "reducibility":
        disc = rec.get("ext")
    elif table in ("simp", "simproc"):
        disc = resolve(rec.get("set"))
    return (table, resolve(rec.get("module")), disc)


def main() -> int:
    args = sys.argv[1:]
    report_path = None
    tables_dir = None
    if "--report" in args:
        i = args.index("--report"); report_path = args[i + 1]; del args[i:i + 2]
    if "--tables-dir" in args:
        i = args.index("--tables-dir"); tables_dir = args[i + 1]; del args[i:i + 2]
    bases = []
    while "--base" in args:
        i = args.index("--base"); bases.append(args[i + 1]); del args[i:i + 2]
    if len(args) != 3 or args[2] not in ("private", "exported", "server"):
        print(__doc__, file=sys.stderr)
        return 2
    dump, vdir, level = args
    tdir = tables_dir or os.path.join(dump, f"tables.{level}")
    out = []

    def say(s):
        out.append(s)
        print(s, flush=True)

    pools = Pools()
    pools.read(dumpfiles.export_file(dump, level))
    pools.read(dumpfiles.extra_file(dump, level))
    say(f"pools {level}: {len(pools.comps)} names, {len(pools.lh)} levels, {len(pools.eh)} expressions")
    own_mods = None
    base_layers = []
    if bases:
        with open(os.path.join(dump, "modules.txt"), encoding="utf-8") as f:
            own_mods = {tuple(json.loads(x)) for x in f if x.strip()}
        for b in bases:
            bp = Pools()
            bp.read(dumpfiles.export_file(b, level), names_only=True)
            bp.read(dumpfiles.extra_file(b, level), names_only=True)
            btd = os.path.join(b, f"tables.{level}")
            brecs = {}
            for t in ("namespace", "instance"):
                with open(os.path.join(btd, f"{t}.jsonl"), encoding="utf-8") as f:
                    brecs[t] = [json.loads(x) for x in f if x.strip()]
            base_layers.append((bp, brecs))
        say(f"layered: own modules {len(own_mods)}, bases {len(bases)}")

    # the probe's records, grouped
    probe = collections.defaultdict(list)
    part_kinds = []  # (name, the kind of the part's own copy), every constant row in module order
    with open(os.path.join(vdir, f"values.{level}.jsonl"), encoding="utf-8") as f:
        for line in f:
            t, _, js = line.rstrip("\n").partition("\t")
            rec = json.loads(js)
            if t == "constant":
                part_kinds.append((tuple(rec["name"]["N"]), rec["kind"]))
            probe[group_key(t, rec, lambda v: tuple(v["N"]) if isinstance(v, dict) and "N" in v else v)].append(rec)
    base_groups = 0
    base_records = 0
    if own_mods is not None:
        # records of base modules: counted, not compared here (records without a module stay)
        for k in [k for k in probe if k[1] is not None and k[1] not in own_mods]:
            base_groups += 1
            base_records += len(probe[k])
        probe = collections.defaultdict(list, {k: v for k, v in probe.items() if k[1] is None or k[1] in own_mods})
        say(f"  probe records of base modules (not compared here): {base_records} in {base_groups} groups")
    probe_tables = {k[0] for k in probe}
    # the kind of a constant row is the kind of the copy the environment resolves the name to
    # (RECORDS.md section 4.1). The probe gives each part's own copy; a name held by several modules
    # is resolved here by Lean's rule, `resolveImportedEntry` (`Lean/Environment.lean:2707-2714`):
    # the copies in module order, a later copy replacing the winner when it subsumes it
    # (`subsumesInfo`, `:2669-2685`; at the level of kinds: a theorem subsumes a theorem or an
    # axiom, an axiom an axiom, nothing else; equal types are checked by CONST-HASH and the
    # loader's realized-theorem check). The probe's `kind` of every row is replaced by the result
    # before the comparison below.
    copies = collections.defaultdict(list)
    for n, pk in part_kinds:
        copies[n].append(pk)

    def subsumes(k1, k2):
        return (k1, k2) in (("thm", "thm"), ("thm", "axiom"), ("axiom", "axiom"))
    resolved_kind = {}
    for n, ks in copies.items():
        w = ks[0]
        for k in ks[1:]:
            if subsumes(k, w):
                w = k
        resolved_kind[n] = w
    changed = 0
    for key, recs in probe.items():
        if key[0] == "constant":
            for r in recs:
                n = tuple(r["name"]["N"])
                if r["kind"] != resolved_kind[n]:
                    r["kind"] = resolved_kind[n]
                    changed += 1
    multi = {n for n, ks in copies.items() if len(ks) > 1}
    say(f"  KIND constant rows {len(part_kinds)}: names held by several modules {len(multi)} "
        f"({sum(len(copies[n]) for n in multi)} rows); rows whose own copy's kind is not the resolved kind {changed}")

    # the extensions the probe found entries of but has no serializer for
    unread = {}
    with open(os.path.join(vdir, f"values.{level}.unread.tsv"), encoding="utf-8") as f:
        next(f)
        for line in f:
            k, c = line.rstrip("\n").split("\t")
            unread[tuple(json.loads(k))] = int(c)

    # the dump's records, grouped
    table_ext = collections.defaultdict(list)
    with open(os.path.join(tdir, "TABLES.tsv"), encoding="utf-8") as f:
        next(f)
        for line in f:
            t, e = line.rstrip("\n").split("\t")
            table_ext[t].append(e)
    dumpg = collections.defaultdict(list)
    dump_tables = set()
    for fn in sorted(os.listdir(tdir)):
        if not fn.endswith(".jsonl"):
            continue
        t = fn[:-6]
        dump_tables.add(t)
        if t in NOT_COMPARED:
            continue
        with open(os.path.join(tdir, fn), encoding="utf-8") as f:
            for line in f:
                rec = json.loads(line)
                dumpg[group_key(t, rec, pools.name_of)].append(rec)

    cmp = Cmp(pools)
    stats = collections.defaultdict(lambda: [0, 0])  # table -> [compared, differing]
    fields = collections.defaultdict(set)
    examples = []
    ok = True
    for key in sorted(set(probe) | set(dumpg), key=lambda k: (k[0], str(k[1]), str(k[2]))):
        t = key[0]
        ps, ds = probe.get(key, []), dumpg.get(key, [])
        n = max(len(ps), len(ds))
        st = stats[t]
        for i in range(n):
            st[0] += 1
            if i >= len(ps) or i >= len(ds):
                st[1] += 1
                if len(examples) < 30:
                    examples.append(f"{t} {key[1]} {key[2]} record {i}: only in the "
                                    f"{'dump' if i < len(ds) else 'probe'}")
                continue
            p, d = ps[i], ds[i]
            fields[t].update(p.keys())
            if not cmp.eq(p, d, t, ""):
                st[1] += 1
                if len(examples) < 30:
                    examples.append(f"{t} {key[1]} {key[2]} record {i}: dump {json.dumps(d)[:300]} probe {json.dumps(p)[:300]}")
    # the state route
    st_ns = set()
    st_scoped = []
    with open(os.path.join(vdir, f"state.{level}.jsonl"), encoding="utf-8") as f:
        for line in f:
            j = json.loads(line)
            if j["kind"] == "namespace":
                st_ns.add(tuple(j["name"]["N"]))
            else:
                st_scoped.append((tuple(j["ns"]["N"]), tuple(j["name"]["N"]), j["priority"], j["attrKind"]))
    dump_ns = set()
    for k, recs in dumpg.items():
        if k[0] == "namespace":
            dump_ns.update(pools.name_of(r["name"]) for r in recs)
    for bp, brecs in base_layers:
        dump_ns.update(bp.name_of(r["name"]) for r in brecs["namespace"])
    # `getNamespaces` also holds the anonymous name's entry only if registered; compare as sets
    ns_only_state = st_ns - dump_ns
    ns_only_dump = dump_ns - st_ns
    dump_scoped = []
    for bp, brecs in base_layers:
        for r in brecs["instance"]:
            if r.get("scope") == "scoped":
                dump_scoped.append((bp.name_of(r["ns"]), bp.name_of(r["globalName"]), r["priority"], r["attrKind"]))
    for k, recs in dumpg.items():
        if k[0] == "instance":
            for r in recs:
                if r.get("scope") == "scoped":
                    dump_scoped.append((pools.name_of(r["ns"]), pools.name_of(r["globalName"]), r["priority"], r["attrKind"]))
    sc_state = collections.Counter(st_scoped)
    sc_dump = collections.Counter(dump_scoped)

    say(f"VALUES {level}: per table, rows compared / differing; fields compared")
    for t in sorted(stats):
        c, dcount = stats[t]
        say(f"  {t}: {c} compared, {dcount} differing; fields {sorted(fields[t])}")
        if dcount:
            ok = False
    missing_tables = sorted(t for t in dump_tables if t not in NOT_COMPARED and t not in probe_tables
                            and any(k[0] == t for k in dumpg))
    if missing_tables:
        ok = False
        say(f"  FAIL dump tables with rows and no second-route record: {missing_tables}")
    for (t, f), c in sorted(cmp.missing_in_probe.items()):
        reason = UNCOMPARED_FIELDS.get((t, f))
        say(f"  uncompared field {t}.{f} ({c} rows): {reason or 'NO REASON'}")
        if reason is None:
            ok = False
    for (t, f), c in sorted(cmp.missing_in_dump.items()):
        ok = False
        say(f"  FAIL field {t}.{f} of the probe missing in the dump ({c} rows)")
    for t in sorted(NOT_COMPARED):
        if t in dump_tables:
            say(f"  not compared: table {t}: {NOT_COMPARED[t]}")
    # an extension the dump reads must not be among the probe's unread ones
    dumped_user = set()
    for t, exts in table_ext.items():
        for e in exts:
            parts = e.split(".")
            dumped_user.add(e if not e.startswith("_private.") else ".".join(parts[parts.index("0") + 1:]))

    def user(comps):
        if comps and comps[0] == "_private":
            comps = comps[comps.index(0) + 1:]
        return ".".join(str(c) for c in comps)
    unread_dumped = sorted(user(k) for k in unread if user(k) in dumped_user)
    if unread_dumped:
        ok = False
        say(f"  FAIL extensions the dump reads that the probe has no serializer for: {unread_dumped}")
    say(f"  not dumped (no table; GK-8 survey decisions, gates/extension_readers.py): {len(unread)} extensions, "
        f"{sum(unread.values())} entries")
    ns_ok = not ns_only_state and not ns_only_dump
    ok &= ns_ok
    say(f"  STATE namespaces: getNamespaces {len(st_ns)}, distinct dumped namespace names {len(dump_ns)}, "
        f"only in getNamespaces {len(ns_only_state)} {sorted(ns_only_state)[:5]}, only in the dump {len(ns_only_dump)} "
        f"{sorted(ns_only_dump)[:5]}")
    sc_ok = sc_state == sc_dump
    ok &= sc_ok
    say(f"  STATE scoped instances: activation adds {sum(sc_state.values())}, dumped scoped rows {sum(sc_dump.values())}, "
        f"namespaces {len({s[0] for s in st_scoped})}, differing {sum(((sc_state - sc_dump) + (sc_dump - sc_state)).values())}")
    for e in examples:
        say(f"  e.g. {e}")
    total = sum(c for c, _ in stats.values())
    diff = sum(d for _, d in stats.values())
    say(f"VALUES {'PASS' if ok else 'FAIL'} {level}: {len(stats)} tables, {total} rows compared, {diff} differing")
    if report_path:
        with open(report_path, "w", encoding="utf-8") as f:
            f.write("\n".join(out) + "\n")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
