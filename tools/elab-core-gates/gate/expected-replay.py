#!/usr/bin/env python3
"""expected-replay.py: the expected outcome of replaying a lean4export file
through oxilean-verify, computed from the export's own records and from the
name lists real Lean wrote (ecp-e0-dump-a's probe), never from the Rust reader.

Usage:
  python3 -I expected-replay.py EXPORT FULL_LIST EXCLUDED EXPECTED_EXPORT OUT_JSON OUT_NAMES
                                 [--base-modules FILE]… [--base-replay JSON]… [--blocks FILE] [--nested]

  EXPORT           the export (Init.ndjson of tools/lean-library-dump)
  FULL_LIST        init-constants.tsv: every constant of Init's environment
                   (probe; JSON component arrays; may list a name in 2+ modules)
  EXCLUDED         excluded-unsafe.tsv: the named, counted exclusion (unsafe constants and
                   the compiler's unsafe-rec auxiliaries, by isUnsafeRecName?)
  EXPECTED_EXPORT  expected-export.json: dump-a's per-kind expectation
  OUT_JSON         expected-replay.json
  OUT_NAMES        expected-replay.names.tsv: one line per declaration event the
                   verifier will report, in file order: the event's primary name
                   as a JSON component array, a TAB, the kind label

What the verifier counts. oxilean-verify reports ONE verdict per declaration
EVENT: each member of a def/thm/opaque record, each axiom record, each quot
record, and each inductive RECORD (a whole mutual group, types + constructors +
recursors, is one event named by its first type). Constructors and recursors are
checked inside their bundle and get no verdict of their own. So

  expected verified = constants of the export
                      - constructors - recursors
                      - (inductive types - inductive records)

and the constants of the export are the full list minus the excluded list.
The plan's formula (constants - constructors - recursors - excluded) is this one
when every inductive record has one type and "constants" means the full list.

Checks (each failure exits 1 and names the constants):
  C1 export names (every constant a record introduces) == FULL_LIST - EXCLUDED,
     compared as component arrays (a dotted rendering collides on private names)
  C2 no record of the export is unsafe (isUnsafe true, or safety "unsafe"/"partial")
  C3 per-kind counts == EXPECTED_EXPORT per_kind, and the total
  C4 no constant is introduced twice
The expected verified count is written only when all checks pass.

A layered export (tools/lean-library-dump RECORDS.md section 3, a library over its bases):
  --base-modules FILE  a base dump's modules.txt (repeatable): the export holds the names the library
                       OWNS, those whose first row in FULL_LIST (the probe's list of the canonical
                       environment, in environment order) is in a module of no base; C1 compares
                       the export with owned - EXCLUDED. Also written: cross_library_names (rows of
                       the library's modules whose name a base owns: replayed from the base's export)
                       and duplicate_rows_in_library (names the library owns with rows in several
                       of its modules: names, their second rows, all their rows).
  --base-replay JSON   a base's expected-replay.json written with the nested classes (--nested): its
                       tainted names (below) seed the dependents of this export.
  --blocks FILE        the probe's inductive-blocks.tsv (Lean's InductiveVal fields per block): the
                       second route of the block fields; every inductive record of the export must
                       equal its block (number of types, numParams, numIndices, numNested, isUnsafe)
                       and every block whose first type the export holds must be a record.
  --nested             write the nested classes without bases (each of the options above implies it).
Nested classes, from the export's own records (the first type's fields): numNested > 0 and
numParams > 0 is `nested_with_parameters`, which oxilean-kernel refuses by its first rule
(crates/oxilean-kernel/src/inductive/nested.rs:300, num_params != 0): one expected `unsupported`
event each; every other event whose type, value or rule refers, directly or through other constants,
to a constant of such a record (or to a tainted name of a base) is an expected `deferred` event; a
record with numNested > 0 and numParams = 0 is listed as `nested_without_parameters`, predicted
verified. Then verified = events - unsupported - deferred.
"""
import hashlib
import json
import sys
import time


def die(msg):
    sys.stderr.write("FAIL: " + msg + "\n")
    sys.exit(1)


def main():
    argv = sys.argv[1:]
    base_modules_files, base_replays, blocks_path, nested_flag = [], [], None, False
    pos = []
    i = 0
    while i < len(argv):
        if argv[i] == "--base-modules" and i + 1 < len(argv):
            base_modules_files.append(argv[i + 1]); i += 2
        elif argv[i] == "--base-replay" and i + 1 < len(argv):
            base_replays.append(argv[i + 1]); i += 2
        elif argv[i] == "--blocks" and i + 1 < len(argv):
            blocks_path = argv[i + 1]; i += 2
        elif argv[i] == "--nested":
            nested_flag = True; i += 1
        else:
            pos.append(argv[i]); i += 1
    if len(pos) != 6:
        sys.stderr.write(__doc__)
        sys.exit(2)
    export, full_list, excluded_path, expected_export, out_json, out_names = pos
    nested_mode = nested_flag or bool(base_modules_files or base_replays or blocks_path)
    ind_records = []  # (first type name, types, numParams, numIndices, numNested, isUnsafe, all names)
    event_exprs = []  # per event: the expression indices of its types, values and rules
    t0 = time.time()
    sha = hashlib.sha256()
    names = [None]  # index 0 = anonymous
    kinds = {"axiom": 0, "defn": 0, "thm": 0, "opaque": 0, "quot": 0,
             "induct": 0, "ctor": 0, "rec": 0}
    records = {"axiom": 0, "def": 0, "thm": 0, "opaque": 0, "quot": 0, "inductive": 0}
    events = []  # (primary name tuple, kind label)
    introduced = {}  # name tuple -> kind
    unsafe = []
    dup = []
    meta = None
    lines = 0
    mdata_records = 0
    nondep_true = 0

    def intro(n, kind):
        if n in introduced:
            dup.append(n)
        introduced[n] = kind
        kinds[kind] += 1

    with open(export, "rb") as f:
        for raw in f:
            sha.update(raw)
            lines += 1
            if meta is None:
                meta = json.loads(raw)["meta"]
                continue
            # keys are sorted (Lean's Json.compress); detect the record type by
            # its first key, which for these shapes is unambiguous
            if raw.startswith(b'{"in":'):
                d = json.loads(raw)
                idx = d["in"]
                if idx != len(names):
                    die("name index %d out of order (expected %d)" % (idx, len(names)))
                if "str" in d:
                    names.append(names[d["str"]["pre"]] + (d["str"]["str"],)
                                 if names[d["str"]["pre"]] else (d["str"]["str"],))
                else:
                    pre = names[d["num"]["pre"]] or ()
                    names.append(pre + (d["num"]["i"],))
                continue
            if raw.startswith(b'{"ie":') or raw.startswith(b'{"il":') \
                    or raw[2:4] in (b'ap', b'bv', b'co', b'fo'):
                if b'"mdata":' in raw[:40]:
                    mdata_records += 1
                if b'"letE":' in raw[:40] and b'"nondep":true' in raw:
                    nondep_true += 1
                continue
            d = json.loads(raw)
            (key, body), = d.items()
            if key not in records:
                die("unknown record %r at line %d" % (key, lines))
            records[key] += 1
            if key in ("def", "thm", "opaque"):
                members = body if isinstance(body, list) else [body]
                for m in members:
                    n = names[m["name"]]
                    intro(n, {"def": "defn", "thm": "thm", "opaque": "opaque"}[key])
                    events.append((n, key))
                    event_exprs.append(([n], [m["type"], m["value"]]))
                    if m.get("isUnsafe") is True or m.get("safety") in ("unsafe", "partial"):
                        unsafe.append(n)
            elif key in ("axiom", "quot"):
                n = names[body["name"]]
                intro(n, key)
                events.append((n, key))
                event_exprs.append(([n], [body["type"]]))
                if body.get("isUnsafe") is True:
                    unsafe.append(n)
            else:
                types = body["types"]
                for t in types:
                    intro(names[t["name"]], "induct")
                    if t["isUnsafe"]:
                        unsafe.append(names[t["name"]])
                for c in body["ctors"]:
                    intro(names[c["name"]], "ctor")
                    if c["isUnsafe"]:
                        unsafe.append(names[c["name"]])
                for r in body["recs"]:
                    intro(names[r["name"]], "rec")
                    if r["isUnsafe"]:
                        unsafe.append(names[r["name"]])
                events.append((names[types[0]["name"]], "inductive"))
                t0_ = types[0]
                all_names = [names[t["name"]] for t in types] + [names[c["name"]] for c in body["ctors"]] \
                    + [names[r["name"]] for r in body["recs"]]
                ind_records.append((names[t0_["name"]], len(types), t0_["numParams"], t0_["numIndices"],
                                    t0_["numNested"], bool(t0_["isUnsafe"]), all_names))
                event_exprs.append((all_names, [t["type"] for t in types] + [c["type"] for c in body["ctors"]]
                                    + [r["type"] for r in body["recs"]]
                                    + [x["rhs"] for r in body["recs"] for x in r["rules"]]))

    def load_names(path):
        out = []
        with open(path) as f:
            header = f.readline().rstrip("\n").split("\t")
            col = header.index("name")
            for line in f:
                cells = line.rstrip("\n").split("\t")
                out.append(tuple(json.loads(cells[col])))
        return out

    full = set(load_names(full_list))
    excluded = set(load_names(excluded_path))
    expected_names = full - excluded
    layer = {}
    if base_modules_files:
        base_mods = set()
        for bf in base_modules_files:
            with open(bf) as f:
                base_mods.update(tuple(json.loads(x)) for x in f if x.strip())
        rows = []
        with open(full_list) as f:
            header = f.readline().rstrip("\n").split("\t")
            cn, cm = header.index("name"), header.index("module")
            for line in f:
                cells = line.rstrip("\n").split("\t")
                rows.append((tuple(json.loads(cells[cn])), tuple(json.loads(cells[cm]))))
        first_mod = {}
        for n, m in rows:
            first_mod.setdefault(n, m)
        owned = {n for n, m in first_mod.items() if m not in base_mods}
        expected_names = owned - excluded
        own_rows = [(n, m) for n, m in rows if m not in base_mods]
        cross = [n for n, m in own_rows if first_mod[n] in base_mods]
        seen_own = set()
        dup_rows = []
        for n, m in own_rows:
            if n in owned:
                if n in seen_own:
                    dup_rows.append(n)
                seen_own.add(n)
        layer = {
            "base_modules": len(base_mods),
            "owned_names": len(owned),
            "owned_excluded": len(owned & excluded),
            "cross_library_names": {"names": len(set(cross)), "rows": len(cross),
                                    "list": sorted([list(n) for n in set(cross)], key=json.dumps)},
            "duplicate_rows_in_library": {"names": len(set(dup_rows)), "second_rows": len(dup_rows),
                                          "rows": sum(1 for n, m in own_rows if n in set(dup_rows)),
                                          "list": sorted([list(n) for n in set(dup_rows)], key=json.dumps)},
        }
    exported = set(introduced)
    missing = sorted(expected_names - exported, key=repr)
    extra = sorted(exported - expected_names, key=repr)
    failures = []
    if missing:
        failures.append("C1: %d listed names absent from the export, e.g. %s"
                        % (len(missing), [list(n) for n in missing[:10]]))
    if extra:
        failures.append("C1: %d export names not in FULL_LIST - EXCLUDED, e.g. %s"
                        % (len(extra), [list(n) for n in extra[:10]]))
    if unsafe:
        failures.append("C2: %d unsafe records in the export, e.g. %s"
                        % (len(unsafe), [list(n) for n in unsafe[:10]]))
    exp = json.load(open(expected_export))
    # expected_export.py writes the kinds the library has; a kind with no constant (Std has no
    # axiom and no quot) is absent there and 0 here
    if {k: v for k, v in exp["per_kind"].items() if v} != {k: v for k, v in kinds.items() if v}:
        failures.append("C3: per kind %s != expected-export.json %s" % (kinds, exp["per_kind"]))
    if exp["expected_export_constants"] != len(introduced):
        failures.append("C3: %d constants != expected-export.json %d"
                        % (len(introduced), exp["expected_export_constants"]))
    if dup:
        failures.append("C4: %d names introduced twice, e.g. %s" % (len(dup), [list(n) for n in dup[:10]]))
    if failures:
        for msg in failures:
            sys.stderr.write("FAIL: " + msg + "\n")
        sys.exit(1)

    constants = len(introduced)
    verified = constants - kinds["ctor"] - kinds["rec"] - (kinds["induct"] - records["inductive"])
    if verified != len(events):
        die("internal: formula %d != events %d" % (verified, len(events)))
    nested = None
    if nested_mode:
        nwp = [r for r in ind_records if r[4] > 0 and r[2] > 0]
        nwo = [r for r in ind_records if r[4] > 0 and r[2] == 0]
        seeds = set()
        for r in nwp:
            seeds.update(r[6])
        base_tainted = set()
        for bj in base_replays:
            bd = json.load(open(bj))
            if "nested" not in bd:
                die("--base-replay %s has no nested classes (write it with --nested)" % bj)
            base_tainted.update(tuple(x) for x in bd["nested"]["tainted_names"])
        tainted = set(seeds) | base_tainted
        deferred = []
        if tainted:
            # one forward pass: the export is dependency-first and a child expression has a smaller
            # index; a record's expressions are tainted when they refer to a tainted name
            etaint = []
            names2 = [None]
            ev_by_first = {}
            for k, (ns, xs) in enumerate(event_exprs):
                ev_by_first[ns[0]] = k
            with open(export, "rb") as f:
                for raw in f:
                    if raw.startswith(b'{"meta"'):
                        continue
                    d = json.loads(raw)
                    if "in" in d:
                        names2.append((names2[d["str"]["pre"]] or ()) + (d["str"]["str"],) if "str" in d
                                      else (names2[d["num"]["pre"]] or ()) + (d["num"]["i"],))
                        continue
                    if "il" in d:
                        continue
                    if "ie" in d:
                        t = False
                        for k2, v in d.items():
                            if k2 == "ie":
                                continue
                            if k2 == "const":
                                t = names2[v["name"]] in tainted
                            elif isinstance(v, dict):
                                for f2 in ("fn", "arg", "type", "body", "value", "expr", "struct"):
                                    if f2 in v and etaint[v[f2]]:
                                        t = True
                        etaint.append(t)
                        continue
                    (key, body), = d.items()
                    if key == "inductive":
                        firsts = [names2[body["types"][0]["name"]]]
                    elif isinstance(body, list):
                        firsts = [names2[m["name"]] for m in body]
                    else:
                        firsts = [names2[body["name"]]]
                    for first in firsts:
                        ns, xs = event_exprs[ev_by_first[first]]
                        if first in seeds:
                            continue
                        if any(etaint[x] for x in xs):
                            deferred.append(first)
                            tainted.update(ns)
        n_unsup = len(nwp)
        verified = verified - n_unsup - len(deferred)
        nested = {
            "nested_with_parameters": sorted([list(r[0]) for r in nwp], key=json.dumps),
            "nested_without_parameters": sorted([list(r[0]) for r in nwo], key=json.dumps),
            "unsupported": n_unsup,
            "deferred": len(deferred),
            "deferred_names": sorted([list(n) for n in deferred], key=json.dumps),
            "tainted_names": sorted([list(n) for n in tainted], key=json.dumps),
            "inductive_records": len(ind_records),
            "mutual_records": sum(1 for r in ind_records if r[1] > 1),
        }
        if blocks_path:
            blocks = {}
            with open(blocks_path) as f:
                header = f.readline().rstrip("\n").split("\t")
                col = {c: k for k, c in enumerate(header)}
                for line in f:
                    c = line.rstrip("\n").split("\t")
                    blocks[tuple(json.loads(c[col["first_type"]]))] = (
                        int(c[col["types"]]), int(c[col["num_params"]]), int(c[col["num_indices"]]),
                        int(c[col["num_nested"]]), c[col["is_unsafe"]] == "1")
            diffs = []
            for r in ind_records:
                b = blocks.get(r[0])
                if b is None or b != tuple(r[1:6]):
                    diffs.append([list(r[0]), list(r[1:6]), list(b) if b else None])
            held = {r[0] for r in ind_records}
            not_records = sorted((list(n) for n in blocks if n in introduced and n not in held), key=json.dumps)
            nested["blocks_check"] = {"records": len(ind_records), "blocks_of_export": len(held & set(blocks)),
                                      "differing": diffs[:20], "blocks_not_records": not_records[:20]}
            if diffs or not_records:
                die("blocks: %d records differ from inductive-blocks.tsv, %d blocks of the export are no record: %s %s"
                    % (len(diffs), len(not_records), diffs[:3], not_records[:3]))
    # the plan's formula over the names the export must hold (a layered export: the owned ones)
    plan_formula = (layer["owned_names"] - layer["owned_excluded"] if layer else len(full) - len(excluded)) \
        - kinds["ctor"] - kinds["rec"]
    with open(out_names, "w") as f:
        for n, k in events:
            f.write(json.dumps(list(n), ensure_ascii=False) + "\t" + k + "\n")
    names_sha = hashlib.sha256(open(out_names, "rb").read()).hexdigest()
    out = {
        "export": export,
        "export_sha256": sha.hexdigest(),
        "export_lines": lines,
        "meta": meta,
        "full_list_distinct": len(full),
        "excluded": len(excluded),
        "constants": constants,
        "per_kind": kinds,
        "records": records,
        "mutual_extra_types": kinds["induct"] - records["inductive"],
        "verified": verified,
        "unsupported": nested["unsupported"] if nested else 0,
        "rejected": 0,
        "plan_formula_value": plan_formula,
        # with the nested classes the formula counts the events (verified + unsupported + deferred)
        "plan_formula_equal": plan_formula == (len(events) if nested is not None else verified),
        "mdata_records": mdata_records,
        "letE_nondep_true_records": nondep_true,
        "events_file": out_names,
        "events_sha256": names_sha,
        "computed_at": time.strftime("%Y-%m-%d %H:%M:%S %z"),
        "seconds": round(time.time() - t0, 1),
    }
    if nested is not None:
        out["deferred"] = nested["deferred"]
        out["events"] = len(events)
        out["nested"] = nested
    if layer:
        out["layered"] = layer
    with open(out_json, "w") as f:
        json.dump(out, f, indent=1, ensure_ascii=False)
        f.write("\n")
    print(json.dumps({k: out[k] for k in ("constants", "per_kind", "records", "verified",
                                          "plan_formula_value", "mdata_records",
                                          "letE_nondep_true_records", "seconds")}))


if __name__ == "__main__":
    main()
