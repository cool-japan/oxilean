#!/usr/bin/env python3
"""Gates G-1, G-2, G-3, G-4 and G-7 of the library dump (wave E0, part 1b).

usage: check_dump.py GATE_DIR DUMP_DIR [--level private|exported|server|both|all] [--report FILE]
                     [--out-dir DIR] [--base DUMP_DIR]…

The dump directory is only read (it may be read-only); derived files (visibility-by-module.tsv,
made-axioms-duplicates.tsv) go to --out-dir (default GATE_DIR).

GATE_DIR holds the probe's files (part 1a, written before the dump ran): expected-tables.*.tsv,
init-constants.tsv, excluded-unsafe.tsv, expected-export.json, mdata-census.tsv,
exported-vs-private.tsv. DUMP_DIR holds the dump (<root>*.ndjson, tables.*/, root-module.txt).

G-1  every table count equals the probe: per (extension, module) the records of the dump equal the
     probe's module-entry count (`ext:` rows), the `constant` rows equal the module's constNames,
     and the semantic second-route rows (`sem:`) equal what the records imply.
G-2  every constant a declaration or a table record refers to resolves in the level's export; the
     rest is explained by the excluded list (private) or the `dangling` table (exported), counted.
G-3  (exported) per module, the exported constants and bodies are a subset of the private ones;
     dropped and hidden counts equal the probe's `.olean` comparison; written to
     OUT_DIR/visibility-by-module.tsv; the made axioms reconciled per row (hidden-value rows =
     constants the exported export writes as axioms + duplicate rows of realized theorems, listed in
     OUT_DIR/made-axioms-duplicates.tsv, residual 0).
G-1 also: the server level (tables of the `.olean.server` parts) against expected-tables.server.tsv;
     the constant copies (GK-6) against the probe's constant lists; every option declaration
     against the probe's options.tsv.
G-4 also: the dump's exclusion rule (safety field) and the probe's (isUnsafe, isUnsafeRecName?)
     give equal name sets.
G-4  the export's constants equal the probe's list minus the excluded list (count, per kind, names).
G-7  (private) every constant's mdata tree count in the export equals the probe's census: proves
     `exportMData` was on (a stripped `mdata` node changes a count).

--base DUMP_DIR (repeatable, lowest library first): DUMP_DIR is a layered dump (RECORDS.md section 3)
     over these bases. GATE_DIR is then the probe of the canonical environment (`--base-root`). The
     gates compare the dump's OWN modules (its modules.txt): G-1 takes the probe's per-module rows of
     own modules only (the base modules' rows are G-1b's, check_g1b.py); G-4 expects the names whose
     first row is in an own module; a reference that the dump's export does not hold resolves, by
     name, in a base's export of the same level ("a constant of a base at this level", counted) or
     in a base's excluded rows; the semantic rows read the bases' tables together with the dump's
     (by name), because a name's attributes can come from a base module; G-7 compares the owned
     names; G-3 counts the rows of names a base owns apart (the base's export decides them).
Exit 0 when every gate passes, 1 otherwise. Streams the export line by line.
"""
import collections
import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import dumpfiles  # noqa: E402

# table -> fields that name constants (top level), and nested places (handled in refs_of)
CONST_FIELDS = {
    "protected": ["name"], "alias": ["target"], "original_const_kind": ["name"],
    "reducibility": ["name"], "class": ["name"], "instance": ["globalName"],
    "default_instance": ["className", "instanceName"], "structure": ["name"],
    "projection_fn": ["name", "ctorName"], "aux_parent_proj": ["name"], "aux_recursor": ["name"],
    "sparse_cases_on": ["name"], "sparse_cases_on_info": ["name", "indName"],
    "no_confusion": ["name"], "rec_ext": ["name"], "matcher_like": ["name"], "matcher": ["name"],
    "structural_eqn_info": ["name", "declName"], "wf_eqn_info": ["name", "declName", "declNameNonRec"],
    "partial_fixpoint_eqn_info": ["name", "declName"], "structural_rec_arg_pos": ["name"],
    "eqn_options": ["name"], "congr": ["theoremName", "funName"], "simproc_decl": ["declName"],
    "simproc": ["declName"], "ext": ["declName"], "refl": ["name"], "symm": ["name"],
    "defeq": ["name"], "backward_defeq": ["name"], "elab_as_elim": ["name"],
    "elab_without_expected_type": ["name"], "match_pattern": ["name"], "coe_decl": ["name"],
    "coe": ["name"], "custom_eliminator": ["elimName"], "deprecated": ["name"],
    "unification_hint": ["val"], "recursor": ["name"], "macro": ["declName"],
    "app_unexpander": ["declName"], "delab": ["declName"], "decl_range": ["name"],
    "doc_string": ["name"], "inherit_doc": ["name", "target"], "constant": ["name"],
    "builtin_simproc": [], "builtin_simproc_decl": [], "option": [], "module": [],
    "namespace": [], "module_doc": [], "visibility": [], "dangling": [], "simp": [],
    # gatekeeper GK-6 (2) and GK-8
    "constant_copy": ["name"], "pp_using_anonymous_constructor": ["name"], "pp_nodot": ["name"],
    "meta": ["name"], "identifier_suggest_incorrect_to_existing": [],
    "identifier_suggest_existing_to_incorrect": ["existing"], "deprecated_arg": ["declName"],
    "deprecated_syntax": [], "deprecated_syntax_replacement": ["declName"], "deprecated_module": [],
    "exported_axioms": ["name"], "attribute": ["ref"], "completion_black_list": ["name"],
    "verso_doc_string": ["name"], "recommended_spelling_by_name": ["name"], "recommended_spelling": [],
    "tactic_alternative": [], "tactic_tag": [], "tactic_doc_ext": [], "tactic_name": [],
    "noncomputable": ["name"], "extern": ["name"], "implemented_by": ["name", "impl"],
    # GK-8, round 2
    "congr_kinds": ["name"], "fun_ind_info": ["name", "funName", "funIndName"], "monotone": ["name"],
    "method_specs": ["name", "clsName"],
}
# tables whose records are not entries of one module's extension
NON_EXT = {"module", "constant", "builtin_simproc", "builtin_simproc_decl", "option",
           "visibility", "dangling", "constant_copy"}


def user_ext_name(ext):
    """`_private.<Module>.0.<name>` -> `<name>` (how a private extension's name is registered)."""
    if ext.startswith("_private."):
        parts = ext.split(".")
        return ".".join(parts[parts.index("0") + 1:])
    return ext


def name_key(comps):
    return json.dumps(comps, separators=(",", ":"), ensure_ascii=False)


class Pools:
    """Names (as component lists) and expression facts of an export plus its extra file."""

    def __init__(self):
        self.names = [[]]
        self.expr_mdata = []      # per expr index: mdata tree count
        self.expr_consts = []     # per expr index: constant name index for `const`, else -1

    def name_record(self, j):
        idx = j["in"]
        if idx != len(self.names):
            raise ValueError(f"name index {idx} out of order")
        if "str" in j:
            self.names.append(self.names[j["str"]["pre"]] + [j["str"]["str"]])
        else:
            self.names.append(self.names[j["num"]["pre"]] + [j["num"]["i"]])

    def expr_record(self, j):
        idx = j["ie"]
        if idx != len(self.expr_mdata):
            raise ValueError(f"expr index {idx} out of order")
        m = 0
        c = -1
        md = self.expr_mdata
        if "mdata" in j:
            m = md[j["mdata"]["expr"]] + 1
        elif "app" in j:
            m = md[j["app"]["fn"]] + md[j["app"]["arg"]]
        elif "lam" in j:
            m = md[j["lam"]["type"]] + md[j["lam"]["body"]]
        elif "forallE" in j:
            m = md[j["forallE"]["type"]] + md[j["forallE"]["body"]]
        elif "letE" in j:
            x = j["letE"]
            m = md[x["type"]] + md[x["value"]] + md[x["body"]]
        elif "proj" in j:
            m = md[j["proj"]["struct"]]
        elif "const" in j:
            c = j["const"]["name"]
        md.append(m)
        self.expr_consts.append(c)

    def key(self, idx):
        return name_key(self.names[idx])


def read_export(path, pools, want_decls=True):
    """Stream an export: pools, and the declarations (name idx, kind, expr idxs, extra refs)."""
    decls = []
    with open(path, encoding="utf-8") as f:
        for line in f:
            # Lean's `Json.compress` sorts object keys, so the pool key is not always first
            j = json.loads(line)
            if "in" in j:
                pools.name_record(j)
                continue
            if "il" in j:
                continue
            if "ie" in j:
                pools.expr_record(j)
                continue
            if "meta" in j or not want_decls:
                continue
            if "inductive" in j:
                b = j["inductive"]
                for t in b["types"]:
                    decls.append((t["name"], "induct", [t["type"]], t["all"] + t["ctors"]))
                for c in b["ctors"]:
                    decls.append((c["name"], "ctor", [c["type"]], [c["induct"]]))
                for r in b["recs"]:
                    decls.append((r["name"], "rec", [r["type"]] + [x["rhs"] for x in r["rules"]],
                                  r["all"] + [x["ctor"] for x in r["rules"]]))
                continue
            (k, v), = j.items()
            kind = {"def": "defn", "thm": "thm", "opaque": "opaque", "axiom": "axiom", "quot": "quot"}[k]
            exprs = [v["type"]] + ([v["value"]] if "value" in v else [])
            decls.append((v["name"], kind, exprs, v.get("all", [])))
    return decls


def read_tsv(path):
    with open(path, encoding="utf-8") as f:
        header = f.readline().rstrip("\n").split("\t")
        for line in f:
            yield dict(zip(header, line.rstrip("\n").split("\t")))


def read_jsonl(path):
    if not os.path.exists(path):
        return []
    with open(path, encoding="utf-8") as f:
        return [json.loads(line) for line in f if line.strip()]


DECL_PREFIXES = ('{"def"', '{"thm"', '{"inductive"', '{"axiom"', '{"opaque"', '{"quot"')


class Layer:
    """A base dump at one level, read by name only: its pool names (export and extra file), the
    names its export declares, its `constant` rows and the tables the semantic rows need."""

    SEM_TABLES = ("instance", "class", "structure", "projection_fn", "matcher", "matcher_like",
                  "sparse_cases_on", "no_confusion", "match_pattern", "elab_as_elim",
                  "elab_without_expected_type", "coe_decl", "defeq", "backward_defeq", "protected",
                  "deprecated", "structural_eqn_info", "wf_eqn_info", "partial_fixpoint_eqn_info",
                  "structural_rec_arg_pos", "eqn_options", "recursor", "decl_range", "doc_string",
                  "aux_recursor", "reducibility", "simp", "default_instance", "alias", "constant")

    def __init__(self, dump, level):
        self.names = [[]]
        self.export_keys = set()
        for path, decls in ((dumpfiles.export_file(dump, level), True), (dumpfiles.extra_file(dump, level), False)):
            with open(path, encoding="utf-8") as f:
                for line in f:
                    if line.startswith('{"in"'):
                        j = json.loads(line)
                        if j["in"] != len(self.names):
                            raise ValueError(f"{path}: name index {j['in']} out of order")
                        if "str" in j:
                            self.names.append(self.names[j["str"]["pre"]] + [j["str"]["str"]])
                        else:
                            self.names.append(self.names[j["num"]["pre"]] + [j["num"]["i"]])
                    elif decls and line.startswith(DECL_PREFIXES):
                        j = json.loads(line)
                        if "inductive" in j:
                            b = j["inductive"]
                            for t in b["types"] + b["ctors"] + b["recs"]:
                                self.export_keys.add(name_key(self.names[t["name"]]))
                        else:
                            (_, v), = j.items()
                            self.export_keys.add(name_key(self.names[v["name"]]))
        tdir = os.path.join(dump, f"tables.{level}")
        self.tables = {t: read_jsonl(os.path.join(tdir, f"{t}.jsonl")) for t in self.SEM_TABLES}
        self.const_keys = {self.key(r["name"]) for r in self.tables["constant"]}
        self.excl_keys = {self.key(r["name"]) for r in self.tables["constant"] if r["excluded"] is not None}
        self.modules = [line.strip() for line in open(os.path.join(dump, "modules.txt"), encoding="utf-8") if line.strip()]

    def key(self, idx):
        return name_key(self.names[idx])


def own_modules(dump):
    with open(os.path.join(dump, "modules.txt"), encoding="utf-8") as f:
        return [line.strip() for line in f if line.strip()]


class Report:
    def __init__(self):
        self.lines = []
        self.ok = {}

    def gate(self, g, passed, msg):
        self.ok[g] = self.ok.get(g, True) and passed
        self.lines.append(f"{'PASS' if passed else 'FAIL'}\t{g}\t{msg}")
        print(self.lines[-1], flush=True)

    def note(self, msg):
        self.lines.append(f"NOTE\t{msg}")
        print(self.lines[-1], flush=True)


def keys_consts(keys):
    out = []
    for k in keys:
        if isinstance(k, dict):
            if "const" in k:
                out.append(k["const"]["name"])
            elif "proj" in k:
                out.append(k["proj"]["struct"])
    return out


def record_refs(table, r):
    """(field, name idx) of every constant a record names (not counting expression contents)."""
    out = [(f, r[f]) for f in CONST_FIELDS.get(table, []) if r.get(f) is not None]
    if table == "instance":
        out += [("keys", n) for n in keys_consts(r["keys"])]
    elif table == "structure":
        for fi in r["fieldInfo"]:
            out.append(("fieldInfo.projFn", fi["projFn"]))
        for p in r["parentInfo"]:
            out += [("parentInfo.structName", p["structName"]), ("parentInfo.projFn", p["projFn"])]
    elif table == "sparse_cases_on_info":
        out += [("insterestingCtors", n) for n in r["insterestingCtors"]]
    elif table in ("structural_eqn_info", "wf_eqn_info", "partial_fixpoint_eqn_info"):
        out += [("declNames", n) for n in r["declNames"]]
    elif table == "simp":
        e = r["entry"]
        if "thm" in e:
            t = e["thm"]
            if "decl" in t["origin"]:
                out.append(("origin.decl", t["origin"]["decl"]["name"]))
            out += [("keys", n) for n in keys_consts(t["keys"])]
        elif "toUnfold" in e:
            out.append(("toUnfold", e["toUnfold"]))
        else:
            out.append(("toUnfoldThms.name", e["toUnfoldThms"]["name"]))
            out += [("toUnfoldThms.thms", n) for n in e["toUnfoldThms"]["thms"]]
    elif table in ("simproc", "simproc_decl", "ext", "refl", "symm", "unification_hint", "monotone"):
        out += [("keys", n) for n in keys_consts(r.get("keys", []))]
    elif table == "custom_eliminator":
        out += [("typeNames", n) for n in r["typeNames"]]
    elif table == "deprecated" and r.get("newName") is not None:
        out.append(("newName", r["newName"]))
    elif table == "identifier_suggest_incorrect_to_existing":
        out += [("existing", n) for n in r["existing"]]
    elif table == "exported_axioms":
        out += [("axioms", n) for n in r["axioms"]]
    return out


def record_exprs(table, r):
    if table == "constant_copy":
        return [r["type"]] + ([r["value"]] if r.get("value") is not None else [])
    if table == "instance":
        return [r["val"]]
    if table in ("structural_eqn_info", "wf_eqn_info", "partial_fixpoint_eqn_info"):
        return [r["type"], r["value"]]
    if table == "simp" and "thm" in r["entry"]:
        return [r["entry"]["thm"]["proof"]]
    if table == "structure":
        return [f["autoParam"] for f in r["fieldInfo"] if f.get("autoParam") is not None]
    return []


def check_level(level, gate, dump, rep, priv=None, vis_rows=None, bases=()):
    # the server level's declarations are the exported level's (run.sh checks the files byte for
    # byte); its extra pool continues the exported export's numbering
    tdir = os.path.join(dump, f"tables.{level}")
    pools = Pools()
    decls = read_export(dumpfiles.export_file(dump, level), pools)
    n_export_names = len(pools.names)
    read_export(dumpfiles.extra_file(dump, level), pools, want_decls=False)
    key = pools.key
    exported_names = {d[0] for d in decls}
    exported_keys = {key(d[0]) for d in decls}
    rep.note(f"{level}: export declarations {len(decls)}, names {n_export_names}, pool names incl. extra {len(pools.names)}, exprs {len(pools.expr_mdata)}")
    # layered dump: the bases at this level, read by name; own modules = the dump's modules.txt
    layers = [Layer(b, level) for b in bases]
    base_export_keys = set().union(*(x.export_keys for x in layers)) if layers else set()
    base_const_keys = set().union(*(x.const_keys for x in layers)) if layers else set()
    base_excl_keys = set().union(*(x.excl_keys for x in layers)) if layers else set()
    own_mods = set(own_modules(dump)) if layers else None
    base_mods = set().union(*(set(x.modules) for x in layers)) if layers else set()
    if layers:
        rep.note(f"{level}: bases {len(layers)}: base modules {len(base_mods)}, base export constants {len(base_export_keys)}, "
                 f"base constant names {len(base_const_keys)}, base excluded {len(base_excl_keys)}; own modules {len(own_mods)}")
    # names the dump owns (first row of the probe's list in an own module); None without bases
    owned_keys = None
    if layers and level == "private":
        firstm = {}
        for r in read_tsv(os.path.join(gate, "init-constants.tsv")):
            firstm.setdefault(r["name"], r["module"])
        owned_keys = {n for n, m in firstm.items() if m not in base_mods}

    # ---------------- G-4 (private) ----------------
    if level == "private":
        exp = json.load(open(os.path.join(gate, "expected-export.json"), encoding="utf-8"))
        kinds = collections.Counter(d[1] for d in decls)
        rep.gate("G-4", len(decls) == exp["expected_export_constants"],
                 f"export constants {len(decls)} expected {exp['expected_export_constants']}")
        rep.gate("G-4", dict(kinds) == exp["per_kind"], f"per kind {dict(sorted(kinds.items()))} expected {exp['per_kind']}")
        excluded = {r["name"] for r in read_tsv(os.path.join(gate, "excluded-unsafe.tsv"))}
        listed = {r["name"] for r in read_tsv(os.path.join(gate, "init-constants.tsv"))}
        if owned_keys is not None:
            listed = owned_keys
        want = listed - excluded
        missing = want - exported_keys
        extra = exported_keys - want
        rep.gate("G-4", not missing and not extra,
                 f"names: missing {len(missing)} {sorted(missing)[:5]} extra {len(extra)} {sorted(extra)[:5]}")
        dup = len(decls) - len(exported_names)
        rep.gate("G-4", dup == 0, f"duplicate declarations in the export: {dup}")
        # GK-14: the dump excludes by the safety field (`isUnsafe`, `partial`), the probe lists by
        # `isUnsafe` and the compiler's `isUnsafeRecName?`: two rules, compared as name sets
        probe_reason = {r["name"]: r["reason"] for r in read_tsv(os.path.join(gate, "excluded-unsafe.tsv"))
                        if own_mods is None or r["module"] in own_mods}
        probe_unsafe = {n for n, x in probe_reason.items() if x.startswith("isUnsafe") and x != "isUnsafeRecName"}
        probe_rec = {n for n, x in probe_reason.items() if x == "isUnsafeRecName"}
        crow = read_jsonl(os.path.join(dump, "tables.private", "constant.jsonl"))
        dump_unsafe = {key(r["name"]) for r in crow if r["excluded"] == "isUnsafe"}
        dump_partial = {key(r["name"]) for r in crow if r["excluded"] == "partial"}
        other = {r["excluded"] for r in crow if r["excluded"] not in (None, "isUnsafe", "partial")}
        rep.gate("G-4", dump_partial == probe_rec and dump_unsafe == probe_unsafe and not other,
                 f"exclusion rules: dump partial {len(dump_partial)} = probe isUnsafeRecName {len(probe_rec)} "
                 f"(names equal {dump_partial == probe_rec}); dump isUnsafe {len(dump_unsafe)} = probe isUnsafe {len(probe_unsafe)} "
                 f"(names equal {dump_unsafe == probe_unsafe}); other reasons {sorted(other)}")
    else:
        excluded = set()
        listed = None

    # module of each constant name (first copy) from the constant table
    const_rows = read_jsonl(os.path.join(tdir, "constant.jsonl"))
    excl_keys = {key(r["name"]) for r in const_rows if r["excluded"] is not None}
    if level == "private":
        excl_keys |= excluded
    excl_keys |= base_excl_keys

    # ---------------- G-2: declarations ----------------
    dangling = read_jsonl(os.path.join(tdir, "dangling.jsonl"))
    dangling_pairs = {(r["name"], r["missing"]) for r in dangling}
    # constants used by each declaration's expressions (walk the DAG once with a memo of sets is
    # too heavy; check every `const` expression record instead, then attribute misses through the
    # dangling table)
    used = {c for c in pools.expr_consts if c >= 0}
    base_resolved = {c for c in used if c not in exported_names and key(c) in base_export_keys}
    unresolved_expr = {c for c in used if c not in exported_names and c not in base_resolved}
    unres_keys = {key(c) for c in unresolved_expr}
    dangling_missing = {key(m) for (_, m) in dangling_pairs}
    unexplained = unres_keys - dangling_missing - excl_keys
    decl_ref_unres = set()
    decl_ref_base = 0
    for (n, kind, exprs, refs) in decls:
        for x in refs:
            if x not in exported_names:
                if key(x) in base_export_keys:
                    decl_ref_base += 1
                else:
                    decl_ref_unres.add((key(n), key(x)))
    rep.gate("G-2", not unexplained and not decl_ref_unres,
             f"{level}: const expressions naming a constant outside the export: {len(unres_keys)} "
             f"(dangling-explained {len(unres_keys & dangling_missing)}, excluded-explained {len(unres_keys & excl_keys)}, "
             f"unexplained {len(unexplained)} {sorted(unexplained)[:5]}); declaration fields unresolved {len(decl_ref_unres)}"
             + (f"; a constant of a base at this level: const expressions {len(base_resolved)}, declaration fields {decl_ref_base}" if layers else ""))
    if level == "private":
        rep.gate("G-2", len(dangling) == 0, f"private dangling references: {len(dangling)}")
    else:
        rep.note(f"exported dangling references: {len(dangling)} records, {len({m for _, m in dangling_pairs})} distinct missing constants, {len({n for n, _ in dangling_pairs})} declarations")

    # ---------------- G-2: tables ----------------
    tables = {}
    table_ext = collections.defaultdict(list)
    for r in read_tsv(os.path.join(tdir, "TABLES.tsv")):
        table_ext[r["table"]].append(r["extension"])
    for fn in sorted(os.listdir(tdir)):
        if fn.endswith(".jsonl"):
            tables[fn[:-6]] = read_jsonl(os.path.join(tdir, fn))
    unknown = [t for t in tables if t not in CONST_FIELDS]
    rep.gate("G-2", not unknown, f"{level}: tables without a reference spec: {unknown}")
    # names a table may hold that are not constants of the level's export, each a counted category:
    # (a) excluded constants (unsafe, `_unsafe_rec`); (b) `decl_range` entries of structure fields
    # that are not constants (`<Structure>.<field>` of an inherited field); (c) at the exported
    # level, constants the level drops (the visibility record says `visible: false`)
    struct_keys = {key(r["name"]) for r in tables.get("structure", [])}
    for x in layers:
        struct_keys |= {x.key(r["name"]) for r in x.tables["structure"]}
    dropped_keys = set()
    if level in ("exported", "server") and priv is not None:
        pk = priv[1].key
        vis_any = collections.defaultdict(bool)
        for r in (vis_rows if vis_rows is not None else tables.get("visibility", [])):
            vis_any[pk(r["name"])] |= r["visible"]
        dropped_keys = {k for k, v in vis_any.items() if not v}
    unres_cat = collections.Counter()
    unres_by = collections.Counter()
    unres_excl = collections.Counter()
    unres_examples = {}
    expr_unres = collections.Counter()
    for t, recs in tables.items():
        for r in recs:
            for (f, n) in record_refs(t, r):
                if n in exported_names:
                    continue
                if not isinstance(n, int) or n < 0 or n >= len(pools.names):
                    unres_by[(t, f)] += 1
                    unres_examples.setdefault((t, f), f"name index {n} out of range")
                    continue
                k = key(n)
                comps = pools.names[n]
                if k in base_export_keys:
                    unres_cat[(t, f, "a constant of a base at this level")] += 1
                elif k in excl_keys:
                    unres_excl[(t, f)] += 1
                elif t == "decl_range" and name_key(comps[:-1]) in struct_keys:
                    unres_cat[(t, f, "structure field, not a constant")] += 1
                elif k in dropped_keys:
                    unres_cat[(t, f, "dropped at this level")] += 1
                else:
                    unres_by[(t, f)] += 1
                    unres_examples.setdefault((t, f), k)
            for e in record_exprs(t, r):
                if e >= len(pools.expr_consts):
                    expr_unres[(t, "bad expr index")] += 1
    # expression contents of table records: every `const` in the extra file must resolve
    extra_unres = collections.Counter()
    for i in range(len(pools.expr_consts)):
        c = pools.expr_consts[i]
        if c >= 0 and c not in exported_names:
            k = key(c)
            if k not in excl_keys and k not in dangling_missing and k not in base_export_keys:
                extra_unres[k] += 1
    rep.gate("G-2", not unres_by and not expr_unres and not extra_unres,
             f"{level}: table references outside the export: unexplained {sum(unres_by.values())} "
             f"{dict(list(unres_by.items())[:8])} e.g. {dict(list(unres_examples.items())[:4])}; "
             f"excluded-explained {sum(unres_excl.values())} {dict(unres_excl)}; other categories {sum(unres_cat.values())} {dict(unres_cat)}; expression consts unexplained {len(extra_unres)}")

    # ---------------- G-1 ----------------
    exp_rows = list(read_tsv(os.path.join(gate, f"expected-tables.{level}.tsv")))
    mods = [r["module"] for r in tables["module"]]
    mod_key = {m: key(m) for m in mods}
    # dump counts per (extension, module)
    got = collections.Counter()
    for t, recs in tables.items():
        if t in NON_EXT:
            continue
        exts = table_ext.get(t, [])
        for r in recs:
            if t == "reducibility":
                ext = "reducibilityCore" if r["ext"] == "core" else "reducibilityExtra"
            elif t in ("simp", "simproc"):
                comps = pools.names[r["set"]]
                if comps and comps[0] == "_private":
                    comps = comps[comps.index(0) + 1:]
                ext = ".".join(str(c) for c in comps)
            else:
                ext = exts[0]
            got[(ext, mod_key[r["module"]])] += 1
    dumped_exts = set()
    for t, exts in table_ext.items():
        dumped_exts.update(user_ext_name(e) for e in exts)
    expected = collections.Counter()
    if own_mods is not None:
        # the per-module rows of the own modules (a base module's rows are G-1b's); environment
        # totals (`*`) are compared below with the bases' tables read in
        exp_rows = [r for r in exp_rows if r["module"] in own_mods or r["module"] == "*"]
    for r in exp_rows:
        if r["table"].startswith("ext:"):
            ext = user_ext_name(r["table"][4:])
            if ext in dumped_exts:
                expected[(ext, r["module"])] += int(r["count"])
    diffs = {k: (expected.get(k, 0), got.get(k, 0)) for k in set(expected) | set(got)
             if expected.get(k, 0) != got.get(k, 0)}
    rep.gate("G-1", not diffs, f"{level}: (extension, module) counts compared {len(set(expected) | set(got))}, "
             f"records {sum(got.values())} expected {sum(expected.values())}, differing {len(diffs)} {dict(list(diffs.items())[:6])}")
    missing_ext = [e for e in dumped_exts if not any(k[0] == e for k in expected) and not any(k[0] == e for k in got)]
    rep.note(f"{level}: dumped extensions with no entries in the library: {sorted(missing_ext)}")
    # constant rows per module
    cexp = {r["module"]: int(r["count"]) for r in exp_rows if r["table"] == "constant"}
    cgot = collections.Counter(mod_key[r["module"]] for r in const_rows)
    cd = {m: (cexp.get(m, 0), cgot.get(m, 0)) for m in set(cexp) | set(cgot) if cexp.get(m, 0) != cgot.get(m, 0)}
    rep.gate("G-1", not cd, f"{level}: constant rows per module: {sum(cgot.values())} expected {sum(cexp.values())}, differing modules {len(cd)}")

    # semantic second route
    sem_exp = collections.Counter()
    for r in exp_rows:
        if r["table"].startswith("sem:"):
            sem_exp[(r["table"], r["module"], r["key"])] += int(r["count"])
    sem_got = collections.Counter()
    # by name key: the bases' tables first (their modules come first), then the dump's own
    const_mod_rows = [(key(r["name"]), mod_key[r["module"]]) for r in const_rows]
    layer_keys = [(x.key, x.tables) for x in layers] + [(key, tables)]

    def all_recs(t):
        for kf, tabs in layer_keys:
            for r in tabs.get(t, []):
                yield kf, r

    def names_of(t, f="name", pred=lambda r: True):
        return {kf(r[f]) for kf, r in all_recs(t) if pred(r) and r.get(f) is not None}

    def count_rows(sem, s, keyf=lambda n: ""):
        for n, m in const_mod_rows:
            if n in s:
                sem_got[(sem, m, keyf(n))] += 1

    inst = {}
    for kf, r in all_recs("instance"):
        if r["scope"] == "global" and r["globalName"] is not None:
            inst[kf(r["globalName"])] = r["priority"]
    count_rows("sem:instance", set(inst), lambda n: str(inst[n]))
    cls = {kf(r["name"]): r["outParams"] for kf, r in all_recs("class")}
    count_rows("sem:class", set(cls), lambda n: "[" + ", ".join(str(x) for x in cls[n]) + "]")
    count_rows("sem:structure", names_of("structure"))
    pf = {kf(r["name"]): r["fromClass"] for kf, r in all_recs("projection_fn")}
    count_rows("sem:projection_fn", set(pf), lambda n: "true" if pf[n] else "false")
    for t, sem in [("matcher", "sem:matcher"), ("matcher_like", "sem:matcher_like"),
                   ("sparse_cases_on", "sem:sparse_cases_on"), ("no_confusion", "sem:no_confusion"),
                   ("match_pattern", "sem:match_pattern"), ("elab_as_elim", "sem:elab_as_elim"),
                   ("elab_without_expected_type", "sem:elab_without_expected_type"), ("coe_decl", "sem:coe_decl"),
                   ("defeq", "sem:defeq"), ("backward_defeq", "sem:backward_defeq"), ("protected", "sem:protected"),
                   ("deprecated", "sem:deprecated"), ("structural_eqn_info", "sem:structural_eqn_info"),
                   ("wf_eqn_info", "sem:wf_eqn_info"), ("partial_fixpoint_eqn_info", "sem:partial_fixpoint_eqn_info"),
                   ("structural_rec_arg_pos", "sem:structural_rec_arg_pos"), ("eqn_options", "sem:eqn_options"),
                   ("recursor", "sem:recursor"), ("decl_range", "sem:decl_range"), ("doc_string", "sem:doc_string")]:
        count_rows(sem, names_of(t))
    # `isRecCore` (Lean/MonadEnv.lean:36) is "the constant is a recursor", not the `recExt` tag
    count_rows("sem:rec", {kf(r["name"]) for kf, r in all_recs("constant") if r["kind"] == "rec"})
    # `isAuxRecursor` (Lean/AuxRecursor.lean:32-38): the `auxRecExt` tag or one of three names
    aux_extra = {name_key(c) for c in (["Eq", "ndrec"], ["Eq", "ndrec_symm"], ["Eq", "ndrecOn"])}
    count_rows("sem:aux_recursor", names_of("aux_recursor") | aux_extra)
    # reducibility: core entries, then extra entries in module order, override; default semireducible
    status = {}
    for kf, r in all_recs("reducibility"):
        if r["ext"] == "core":
            status[kf(r["name"])] = r["status"]
    for kf, r in all_recs("reducibility"):
        if r["ext"] == "extra" and r["scope"] == "global":
            status[kf(r["name"])] = r["status"]
    for n, m in const_mod_rows:
        sem_got[("sem:reducibility", m, status.get(n, "semireducible"))] += 1
    # default simp set (the `simp` attribute's extension), global entries
    simp_key = name_key(["Lean", "Meta", "simpExtension"])
    lemmas, unfold = set(), set()
    for kf, r in all_recs("simp"):
        if kf(r["set"]) == simp_key and r["scope"] == "global":
            e = r["entry"]
            if "thm" in e and "decl" in e["thm"]["origin"]:
                lemmas.add(kf(e["thm"]["origin"]["decl"]["name"]))
            elif "toUnfold" in e:
                unfold.add(kf(e["toUnfold"]))
            elif "toUnfoldThms" in e:
                unfold.add(kf(e["toUnfoldThms"]["name"]))
    count_rows("sem:simp_lemma", lemmas)
    count_rows("sem:simp_to_unfold", unfold)
    sem_got[("sem:simp_lemma_names_total", "*", "")] = len(lemmas)
    sem_got[("sem:simp_to_unfold_total", "*", "")] = len(unfold)
    sem_got[("sem:simp_erased_total", "*", "")] = 0
    sem_got[("sem:default_instance_total", "*", "")] = sum(1 for _ in all_recs("default_instance"))
    sem_got[("sem:alias_total", "*", "")] = len({(kf(r["alias"]), kf(r["target"])) for kf, r in all_recs("alias")})
    sem_got[("sem:constant_total", "*", "")] = len({kf(r["name"]) for kf, r in all_recs("constant")})
    # constant_by_module_idx: distinct names per first module (a name a base has belongs to the
    # base's module: no own module counts it)
    first_own = {}
    for n, m in const_mod_rows:
        if n not in base_const_keys:
            first_own.setdefault(n, m)
    for n, m in first_own.items():
        sem_got[("sem:constant_by_module_idx", m, "")] += 1
    keys_all = set(sem_exp) | set(sem_got)
    # zero-count expected rows are not written by the probe
    sd = {k: (sem_exp.get(k, 0), sem_got.get(k, 0)) for k in keys_all if sem_exp.get(k, 0) != sem_got.get(k, 0)}
    by_table = collections.Counter(k[0] for k in sd)
    rep.gate("G-1", not sd, f"{level}: semantic second-route rows {len(keys_all)}, differing {len(sd)} by table {dict(by_table)} e.g. {dict(list(sd.items())[:6])}")

    # ---------------- G-1: constant copies (GK-6 (2)) ----------------
    # every constant row of a name with rows in several modules has its copy; the expected rows come
    # from the probe's constant list (private) or the probe's per-level constant list
    clist = "init-constants.tsv" if level == "private" else f"{level}-constants.tsv"
    plist = list(read_tsv(os.path.join(gate, clist)))
    probe_rows = collections.Counter(r["name"] for r in plist)
    if own_mods is None:
        want_copies = sum(c for c in probe_rows.values() if c > 1)
        multi = {n for n, c in probe_rows.items() if c > 1}
    else:
        # a layered dump writes the copies of its own modules; the rows of every module of the
        # environment (base modules included) decide whether a name has several
        own_rows = [r["name"] for r in plist if r["module"] in own_mods]
        want_copies = sum(1 for n in own_rows if probe_rows[n] > 1)
        multi = {n for n in own_rows if probe_rows[n] > 1}
    copies = tables.get("constant_copy", [])
    names_with_env = {key(r["name"]) for r in copies if r["envCopy"]}
    in_base = set()
    if own_mods is not None:
        # a cross-library name (its first row is a base module's) whose environment copy is the
        # base's: no own row is the environment's (at the exported level an own copy written as an
        # axiom does not replace a base's theorem); CONST-HASH decides it independently (the name is
        # then `base_same`: the environment's hash equals the base export's)
        first_mod = {}
        for r in plist:
            first_mod.setdefault(r["name"], r["module"])
        in_base = {n for n in multi - names_with_env if first_mod.get(n) not in own_mods}
    rep.gate("G-1", len(copies) == want_copies and names_with_env == multi - in_base,
             f"{level}: constant copies {len(copies)} expected {want_copies} (names with rows in several modules {len(multi)}); "
             f"names whose environment copy is among them {len(names_with_env)}"
             + (f"; cross-library names whose environment copy is the base's {len(in_base)} {sorted(in_base)}"
                if own_mods is not None else ""))

    # ---------------- G-1: options (GK-8 (3), GK-13 (3)) ----------------
    if level == "private":
        popt = {r["name"]: r for r in read_tsv(os.path.join(gate, "options.tsv"))}
        dopt = {}
        for r in tables.get("option", []):
            dep = r["deprecation"]
            dopt[key(r["name"])] = (r["type"], r["default"], key(r["declName"]),
                                   json.dumps(r["descr"], ensure_ascii=False, separators=(",", ":")),
                                   "" if dep is None else dep)
        odiff = []
        for n in set(popt) | set(dopt):
            p, d = popt.get(n), dopt.get(n)
            if p is None or d is None:
                odiff.append((n, "missing in probe" if p is None else "missing in dump"))
                continue
            pdep = json.loads(p["deprecation"]) if p["deprecation"] else ""
            ddep = d[4]
            if ddep:
                ddep = {"since": ddep["since"], "text": ddep["text"],
                        "newName": None if ddep["newName"] is None else key(ddep["newName"])}
            if (p["type"], p["default"], p["decl_name"]) != d[:3] or json.loads(p["descr"]) != json.loads(d[3]) or pdep != ddep:
                odiff.append((n, "fields"))
        rep.gate("G-1", not odiff and len(popt) > 0,
                 f"options: probe {len(popt)}, dump {len(dopt)}, differing {len(odiff)} {odiff[:4]}")

    # ---------------- G-7 (private): mdata census ----------------
    if level == "private":
        # the census has one row per constNames row (a theorem realized in several modules is listed
        # once per module, each row computed from the environment's copy); compare per name
        census = {}
        dup_disagree = 0
        for r in read_tsv(os.path.join(gate, "mdata-census.tsv")):
            if r["name"] == "TOTAL":
                continue
            v = int(r["mdata_tree_count"])
            if r["name"] in census and census[r["name"]] != v:
                dup_disagree += 1
            census.setdefault(r["name"], v)
        if owned_keys is not None:
            census = {k: v for k, v in census.items() if k in owned_keys}
        total = sum(census.values())
        got_md = {}
        for (n, kind, exprs, refs) in decls:
            c = sum(pools.expr_mdata[e] for e in exprs)
            if c:
                got_md[key(n)] = c
        md_diff = {k: (census.get(k, 0), got_md.get(k, 0)) for k in set(census) | set(got_md)
                   if census.get(k, 0) != got_md.get(k, 0)}
        rep.gate("G-7", not md_diff and sum(got_md.values()) == total and dup_disagree == 0,
                 f"mdata: constants with mdata {len(got_md)} expected {len(census)}, nodes {sum(got_md.values())} expected {total}, differing {len(md_diff)} {dict(list(md_diff.items())[:4])}")
    return decls, pools, tables


def check_g3(gate, dump, rep, priv, expo, out_dir, bases=()):
    p_decls, p_pools, p_tables = priv
    e_decls, e_pools, e_tables = expo
    vis = e_tables["visibility"]
    pkey = p_pools.key
    by_mod = collections.defaultdict(lambda: collections.Counter())
    for r in vis:
        m = pkey(r["module"])
        c = by_mod[m]
        c["priv"] += 1
        has_body = r["kind"] in ("defn", "thm", "opaque")
        if has_body:
            c["priv_bodies"] += 1
        if r["visible"]:
            c["expo"] += 1
            if r["value"] == "exposed":
                c["expo_bodies"] += 1
            if r["value"] == "hidden":
                c["hidden"] += 1
        else:
            c["dropped"] += 1
        if r["value"] == "exposed" and not has_body:
            c["exposed_without_private_body"] += 1
    probe = {r["module"]: r for r in read_tsv(os.path.join(gate, "exported-vs-private.tsv")) if r["module"] != "TOTAL"}
    # every module the dump owns has its rows (a module without a constant has none on either side)
    own_mods = own_modules(dump)
    absent = [m for m in own_mods if m not in by_mod and m in probe and int(probe[m]["priv_consts"]) > 0]
    rows = ["module\tpriv_consts\texpo_consts\tpriv_bodies\texpo_bodies\tdropped\tvalue_hidden\tstrict_bodies"]
    mism = []
    not_subset = []
    equal_bodies = 0
    for m in sorted(by_mod):
        c = by_mod[m]
        p = probe.get(m)
        if c["exposed_without_private_body"]:
            not_subset.append(m)
        strict = c["expo_bodies"] < c["priv_bodies"]
        if not strict and c["priv_bodies"] > 0:
            equal_bodies += 1
        rows.append(f"{m}\t{c['priv']}\t{c['expo']}\t{c['priv_bodies']}\t{c['expo_bodies']}\t{c['dropped']}\t{c['hidden']}\t{int(strict)}")
        # the probe files the 97 `_unsafe_rec` constants whose exported axiom flips `isUnsafe` under
        # `changed`; the visibility record counts them as hidden values
        if p is None or int(p["dropped"]) != c["dropped"] or int(p["value_hidden"]) + int(p["changed"]) != c["hidden"] \
                or int(p["expo_consts"]) != c["expo"] or int(p["priv_consts"]) != c["priv"]:
            mism.append((m, dict(c), p and {k: p[k] for k in ("priv_consts", "expo_consts", "dropped", "value_hidden")}))
    # written to the output directory, never into the dump (GK-13 (1)); `expo_consts` there counts
    # constant ROWS (a realized theorem has a row per module), not distinct constants
    with open(os.path.join(out_dir, "visibility-by-module.tsv"), "w", encoding="utf-8") as f:
        f.write("\n".join(rows) + "\n")
    tot = collections.Counter()
    for c in by_mod.values():
        tot.update(c)
    rep.gate("G-3", not not_subset and tot["expo_bodies"] < tot["priv_bodies"],
             f"bodies: exported {tot['expo_bodies']} < private {tot['priv_bodies']}; modules with an exposed body the private level lacks: {len(not_subset)}; "
             f"modules whose bodies are all exposed (subset, not strict): {equal_bodies}")
    rep.gate("G-3", not mism and not absent, f"per-module dropped/hidden/const counts equal the probe's .olean comparison: differing modules {len(mism)} {mism[:2]}; "
             f"own modules with constants but no visibility row {len(absent)} {absent[:2]}; "
             f"totals priv {tot['priv']} expo {tot['expo']} dropped {tot['dropped']} hidden {tot['hidden']}")
    # the exported export holds exactly the visible first copies that are not excluded
    pc = {(r["name"]): r for r in p_tables["constant"]}
    # names a base owns (cross-library copies in own modules): the base's export decides them
    base_owned = set()
    for b in bases:
        x = Layer(b, "private")
        base_owned |= x.const_keys
    # a name is a constant of the exported level when any module's exported part has it (a theorem
    # realized in several modules may be visible from a later module only)
    vis_first = set()
    for r in vis:
        if r["visible"] and pc[r["name"]]["excluded"] is None and pkey(r["name"]) not in base_owned:
            vis_first.add(pkey(r["name"]))
    e_keys = {e_pools.key(d[0]) for d in e_decls}
    # GK-13 (2): the made axioms reconciled per row: the hidden-value rows of non-excluded constants
    # are the distinct constants the exported export writes as axioms plus the duplicate rows of
    # names that several modules hold (each listed)
    hidden_all = [r for r in vis if r["visible"] and r["value"] == "hidden" and pc[r["name"]]["excluded"] is None]
    hidden_rows = [r for r in hidden_all if pkey(r["name"]) not in base_owned]
    n_base_owned = len(hidden_all) - len(hidden_rows)
    exposed_names = {pkey(r["name"]) for r in vis if r["visible"] and r["value"] == "exposed"}
    hidden_names = collections.Counter(pkey(r["name"]) for r in hidden_rows)
    e_kind = {e_pools.key(d[0]): d[1] for d in e_decls}
    # (a) names whose visible copies all hide the value: one axiom in the export, the other rows
    # duplicates; (b) names another module exposes (a realized theorem with a body there): the
    # export has that copy (`resolveImportedEntry`: a theorem subsumes the axiom), all rows superseded
    made_axioms = {n for n in hidden_names if n not in exposed_names and e_kind.get(n) == "axiom"}
    superseded = {n for n in hidden_names if n in exposed_names and e_kind.get(n) in ("thm", "defn", "opaque")}
    dup_rows = sorted((n, hidden_names[n] - 1) for n in made_axioms if hidden_names[n] > 1)
    n_dup = sum(c for _, c in dup_rows)
    n_sup = sum(hidden_names[n] for n in superseded)
    unclassified = sorted(set(hidden_names) - made_axioms - superseded)
    residual = len(hidden_rows) - len(made_axioms) - n_dup - n_sup
    rep.gate("G-3", residual == 0 and not unclassified,
             f"made axioms: hidden-value rows {len(hidden_rows)} = constants written as axioms {len(made_axioms)} "
             f"+ duplicate rows of those {n_dup} ({len(dup_rows)} names) + rows superseded by an exposed copy in another "
             f"module {n_sup} ({len(superseded)} names); residual {residual}; unclassified {len(unclassified)} {unclassified[:3]}"
             + (f"; rows of names a base owns (decided by the base's export) {n_base_owned}" if bases else ""))
    dup_rows = dup_rows + sorted((n, -hidden_names[n]) for n in superseded)
    with open(os.path.join(out_dir, "made-axioms-duplicates.tsv"), "w", encoding="utf-8") as f:
        f.write("name\trows (positive: duplicate rows of a made axiom; negative: rows superseded by an exposed copy)\n"
                + "".join(f"{n}\t{c}\n" for n, c in dup_rows))
    rep.gate("G-3", vis_first == e_keys, f"exported export constants {len(e_keys)} = visible non-excluded constants {len(vis_first)}; "
             f"only in export {len(e_keys - vis_first)} {sorted(e_keys - vis_first)[:3]}, only visible {len(vis_first - e_keys)} {sorted(vis_first - e_keys)[:3]}")


def main() -> int:
    args = sys.argv[1:]
    if len(args) < 2:
        print(__doc__, file=sys.stderr)
        return 64
    gate, dump = args[0], args[1]
    level = "all"
    report = None
    out_dir = gate
    if "--level" in args:
        level = args[args.index("--level") + 1]
    if "--report" in args:
        report = args[args.index("--report") + 1]
    if "--out-dir" in args:
        out_dir = args[args.index("--out-dir") + 1]
    bases = [args[i + 1] for i in range(len(args) - 1) if args[i] == "--base"]
    os.makedirs(out_dir, exist_ok=True)
    rep = Report()
    priv = expo = None
    if level in ("private", "both", "all"):
        priv = check_level("private", gate, dump, rep, bases=bases)
    if level in ("exported", "both", "all"):
        expo = check_level("exported", gate, dump, rep, priv, bases=bases)
    if priv and expo:
        check_g3(gate, dump, rep, priv, expo, out_dir, bases=bases)
    if level in ("server", "all"):
        vis = expo[2]["visibility"] if expo else read_jsonl(os.path.join(dump, "tables.exported", "visibility.jsonl"))
        check_level("server", gate, dump, rep, priv, vis_rows=vis, bases=bases)
    ok = all(rep.ok.values())
    rep.lines.append(f"RESULT\t{'PASS' if ok else 'FAIL'}\t" + " ".join(f"{g}={'pass' if v else 'FAIL'}" for g, v in sorted(rep.ok.items())))
    print(rep.lines[-1])
    if report:
        with open(report, "w", encoding="utf-8") as f:
            f.write("\n".join(rep.lines) + "\n")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
