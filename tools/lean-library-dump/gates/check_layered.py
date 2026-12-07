#!/usr/bin/env python3
"""check_layered.py: gates G-L1 (module ownership) and G-L2 (references and copies across libraries)
of a layered dump (RECORDS.md section 3, "Layered dumps").
usage: check_layered.py DUMP_DIR --base DUMP_DIR… --header-modules FILE --expected-modules FILE
                        [--olean-rows FILE] [--expected JSON] [--const-hash-diffs FILE]
                        [--expected-layering JSON] [--report FILE]
  DUMP_DIR           the layered dump
  --base             a base dump (repeatable, lowest library first)
  --header-modules   Lean's header processing of a plain file importing the root
                     (`libraryprobe header`, <name>.modules.tsv: idx, module, flags)
  --expected-modules the library's modules by Lake's rule from the file listing (expected_modules.py)
  --olean-rows       the `.olean` bytes read without Lean (olean_reader.py: module, pos, name, kind,
                     excluded, first), compared with the private `constant` table row by row
  --expected         the numbers written before the dump (expected-std.json: own.private
                     cross_library_names, non_first_rows_first_in_base_module,
                     names_with_rows_in_own_modules_only, non_first_rows_first_in_own_module,
                     constant_copy_rows, constant_copy_names)
  --const-hash-diffs the private CONST-HASH run's <prefix>.diffs.tsv (its `base_replaced` names) and
  --expected-layering expected_layering.py's file: the names whose own copy replaces the base's
G-L1 (a) the bases' modules.txt followed by the dump's equal the header probe's module list;
     (b) the dump's modules.txt as a set equals the library's modules by Lake's rule (orphans, the
     library's modules the environment does not reach, are printed);
     (c) every `module` field of every table, at every level, is an own module;
     (d) the `module` table lists modules.txt in order with idx = base modules + position;
     (e) bases.tsv names exactly the given bases (root, module count, SHA-256 of modules.txt and
     of MANIFEST.tsv);
     (f) the private `constant` table equals the `.olean` rows (module, pos, name, kind, excluded,
     first) row by row.
G-L2 no name is declared by both the dump's export and a base's export (private and exported);
     every own `constant` row with `first` false has a `constant_copy` row; the cross-library names
     and rows and the copies inside the library equal the expected numbers; every name CONST-HASH
     classed as replaced by an own copy is a cross-library name with an own `envCopy` copy, and the
     set equals expected_layering.py's.
Exit 0 pass, 1 fail, 2 usage.
"""
import collections
import hashlib
import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import dumpfiles  # noqa: E402

DECL_PREFIXES = ('{"def"', '{"thm"', '{"inductive"', '{"axiom"', '{"opaque"', '{"quot"')


def name_key(comps):
    return json.dumps(comps, separators=(",", ":"), ensure_ascii=False)


def read_pool_names(paths, want_decls):
    names = [[]]
    decls = set()
    for path, decl_file in paths:
        with open(path, encoding="utf-8") as f:
            for line in f:
                if line.startswith('{"in"'):
                    j = json.loads(line)
                    if j["in"] != len(names):
                        raise ValueError(f"{path}: name index {j['in']} out of order")
                    if "str" in j:
                        names.append(names[j["str"]["pre"]] + [j["str"]["str"]])
                    else:
                        names.append(names[j["num"]["pre"]] + [j["num"]["i"]])
                elif want_decls and decl_file and line.startswith(DECL_PREFIXES):
                    j = json.loads(line)
                    if "inductive" in j:
                        b = j["inductive"]
                        for t in b["types"] + b["ctors"] + b["recs"]:
                            decls.add(name_key(names[t["name"]]))
                    else:
                        (_, v), = j.items()
                        decls.add(name_key(names[v["name"]]))
    return names, decls


def level_paths(dump, level):
    if level == "server":
        return [(dumpfiles.export_file(dump, "exported"), True), (dumpfiles.extra_file(dump, "server"), False)]
    return [(dumpfiles.export_file(dump, level), True), (dumpfiles.extra_file(dump, level), False)]


def read_jsonl(path):
    if not os.path.exists(path):
        return []
    with open(path, encoding="utf-8") as f:
        return [json.loads(line) for line in f if line.strip()]


def lines(path):
    with open(path, encoding="utf-8") as f:
        return [x.strip() for x in f if x.strip()]


def sha(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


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


def opt(args, flag, many=False):
    vals = [args[i + 1] for i in range(len(args) - 1) if args[i] == flag]
    return vals if many else (vals[-1] if vals else None)


def main() -> int:
    args = sys.argv[1:]
    if not args or args[0].startswith("--"):
        print(__doc__, file=sys.stderr)
        return 2
    dump = args[0]
    bases = opt(args, "--base", many=True)
    hdr = opt(args, "--header-modules")
    expmods = opt(args, "--expected-modules")
    if not bases or not hdr or not expmods:
        print(__doc__, file=sys.stderr)
        return 2
    olean = opt(args, "--olean-rows")
    expected = opt(args, "--expected")
    chdiffs = opt(args, "--const-hash-diffs")
    explayer = opt(args, "--expected-layering")
    report = opt(args, "--report")
    rep = Report()

    own = lines(os.path.join(dump, "modules.txt"))
    base_mods = []
    for b in bases:
        base_mods += lines(os.path.join(b, "modules.txt"))
    n_base = len(base_mods)
    own_set = set(own)

    # ---------------- G-L1 (a) ----------------
    with open(hdr, encoding="utf-8") as f:
        f.readline()
        hmods = [x.rstrip("\n").split("\t")[1] for x in f if x.strip()]
    env = base_mods + own
    first_diff = next((i for i in range(max(len(env), len(hmods))) if i >= len(env) or i >= len(hmods) or env[i] != hmods[i]), None)
    rep.gate("G-L1", first_diff is None,
             f"(a) bases' modules {n_base} + own {len(own)} = header probe's {len(hmods)} in order; first differing index {first_diff}")
    # ---------------- G-L1 (b) ----------------
    lib = set(lines(expmods))
    orphans = sorted(lib - own_set)
    foreign = sorted(own_set - lib)
    rep.gate("G-L1", not orphans and not foreign and len(own) == len(own_set),
             f"(b) own modules {len(own_set)} = the library's modules by Lake's rule {len(lib)}; orphans (library modules "
             f"not reached) {len(orphans)} {orphans[:3]}; own modules outside the library {len(foreign)} {foreign[:3]}; "
             f"duplicates {len(own) - len(own_set)}")
    # ---------------- G-L1 (c), (d) ----------------
    bad_mod = collections.Counter()
    examples = {}
    pools = {}
    for level in ("private", "exported", "server"):
        tdir = os.path.join(dump, f"tables.{level}")
        if not os.path.isdir(tdir):
            rep.gate("G-L1", False, f"(c) no tables.{level}")
            continue
        names, decls = read_pool_names(level_paths(dump, level), want_decls=level != "server")
        pools[level] = (names, decls)
        nrec = 0
        for fn in sorted(os.listdir(tdir)):
            if not fn.endswith(".jsonl"):
                continue
            t = fn[:-6]
            for r in read_jsonl(os.path.join(tdir, fn)):
                m = r.get("module")
                if m is None:
                    continue
                nrec += 1
                if t == "visibility":
                    # the visibility record refers into the private run's pools (RECORDS.md 5.2)
                    k = name_key(pools["private"][0][m]) if "private" in pools else None
                else:
                    k = name_key(names[m]) if isinstance(m, int) and 0 <= m < len(names) else None
                if k not in own_set:
                    bad_mod[(level, t)] += 1
                    examples.setdefault((level, t), k)
        rep.note(f"(c) {level}: records with a module field {nrec}")
        if level == "private" or level == "exported" or level == "server":
            mt = read_jsonl(os.path.join(tdir, "module.jsonl"))
            got = [(name_key(names[r["module"]]), r["idx"]) for r in mt]
            want = [(m, n_base + i) for i, m in enumerate(own)]
            rep.gate("G-L1", got == want, f"(d) {level}: module table {len(got)} rows = modules.txt with idx {n_base}.."
                     f"{n_base + len(own) - 1}; first differing {next((i for i in range(max(len(got), len(want))) if i >= len(got) or i >= len(want) or got[i] != want[i]), None)}")
    rep.gate("G-L1", not bad_mod, f"(c) records whose module is not an own module: {sum(bad_mod.values())} "
             f"{dict(list(bad_mod.items())[:6])} e.g. {dict(list(examples.items())[:3])}")
    # ---------------- G-L1 (e) ----------------
    bt = os.path.join(dump, "bases.tsv")
    want_bt = ["root\tmodules\tmodules_sha256\tmanifest_sha256"]
    for b in bases:
        want_bt.append("\t".join([lines(os.path.join(b, "root-module.txt"))[0], str(len(lines(os.path.join(b, "modules.txt")))),
                                  sha(os.path.join(b, "modules.txt")), sha(os.path.join(b, "MANIFEST.tsv"))]))
    got_bt = lines(bt) if os.path.exists(bt) else []
    rep.gate("G-L1", got_bt == want_bt, f"(e) bases.tsv {len(got_bt) - 1 if got_bt else 'absent'} line(s) = the given bases "
             f"{len(bases)}: {'equal' if got_bt == want_bt else 'DIFFERS ' + str([x for x in got_bt if x not in want_bt][:2])}")
    # ---------------- G-L1 (f) ----------------
    names_p = pools["private"][0]
    crow = read_jsonl(os.path.join(dump, "tables.private", "constant.jsonl"))
    if olean:
        def text(k):
            return ".".join(str(c) for c in json.loads(k))
        d_rows = sorted((text(name_key(names_p[r["module"]])), r["pos"], name_key(names_p[r["name"]]), r["kind"],
                         r["excluded"] or "", "1" if r["first"] else "0") for r in crow)
        o_rows = []
        own_text = {text(m) for m in own}
        with open(olean, encoding="utf-8") as f:
            f.readline()
            for x in f:
                p = x.rstrip("\n").split("\t")
                if p[0] in own_text:
                    o_rows.append((p[0], int(p[1]), p[2], p[3], p[4], p[5]))
        o_rows.sort()
        fd = next((i for i in range(max(len(d_rows), len(o_rows))) if i >= len(d_rows) or i >= len(o_rows) or d_rows[i] != o_rows[i]), None)
        rep.gate("G-L1", fd is None, f"(f) constant rows {len(d_rows)} = .olean rows {len(o_rows)} row by row; first differing "
                 f"{fd} {(d_rows[fd] if fd is not None and fd < len(d_rows) else None, o_rows[fd] if fd is not None and fd < len(o_rows) else None) if fd is not None else ''}")
    # ---------------- G-L2 ----------------
    base_layers = []
    for b in bases:
        bl = {}
        for level in ("private", "exported"):
            bl[level] = read_pool_names(level_paths(b, level), want_decls=True)
        bc = read_jsonl(os.path.join(b, "tables.private", "constant.jsonl"))
        bnames = bl["private"][0]
        base_layers.append((bl, {name_key(bnames[r["name"]]) for r in bc}))
    for level in ("private", "exported"):
        own_decls = pools[level][1]
        both = set()
        for bl, _ in base_layers:
            both |= own_decls & bl[level][1]
        rep.gate("G-L2", not both and own_decls, f"{level}: names declared by both the dump's export ({len(own_decls)}) and a "
                 f"base's export: {len(both)} {sorted(both)[:3]}")
    base_keys = set().union(*(x[1] for x in base_layers))
    copies = read_jsonl(os.path.join(dump, "tables.private", "constant_copy.jsonl"))
    copy_pos = {(r["module"], r["pos"]) for r in copies}
    nonfirst = [r for r in crow if not r["first"]]
    nocopy = [r for r in nonfirst if (r["module"], r["pos"]) not in copy_pos]
    rows_by_name = collections.Counter(name_key(names_p[r["name"]]) for r in crow)
    cross_names = {k for k in rows_by_name if k in base_keys}
    cross_rows = sum(rows_by_name[k] for k in cross_names)
    inside_names = {k for k, c in rows_by_name.items() if c > 1 and k not in base_keys}
    inside_rows = sum(rows_by_name[k] for k in inside_names)
    nonfirst_inside = sum(1 for r in nonfirst if name_key(names_p[r["name"]]) not in base_keys)
    copy_names = {name_key(names_p[r["name"]]) for r in copies}
    got = {"cross_library_names": len(cross_names), "non_first_rows_first_in_base_module": cross_rows,
           "names_with_rows_in_own_modules_only": len(inside_names), "non_first_rows_first_in_own_module": nonfirst_inside,
           "constant_copy_rows": len(copies), "constant_copy_names": len(copy_names)}
    rep.gate("G-L2", not nocopy, f"own rows with first false {len(nonfirst)}, without a constant_copy row {len(nocopy)}; "
             f"cross-library names {len(cross_names)} ({cross_rows} rows); names with several rows inside the library "
             f"{len(inside_names)} ({inside_rows} rows); constant_copy {len(copies)} rows of {len(copy_names)} names")
    if expected:
        exp = json.load(open(expected, encoding="utf-8"))["own"]["private"]
        diff = {k: (exp[k], v) for k, v in got.items() if exp.get(k) != v}
        rep.gate("G-L2", not diff, f"counts against the numbers written before the dump: differing {diff}")
    if chdiffs and explayer:
        replaced = []
        with open(chdiffs, encoding="utf-8") as f:
            for x in f:
                p = x.rstrip("\n").split("\t")
                if p[0] == "base_replaced":
                    replaced.append(p[1])
        env_copy_cross = {".".join(str(c) for c in json.loads(name_key(names_p[r["name"]])))
                          for r in copies if r["envCopy"] and name_key(names_p[r["name"]]) in base_keys}
        want = sorted(x["name"] for x in json.load(open(explayer, encoding="utf-8"))["private"]["replaced"])
        not_cross = sorted(set(replaced) - env_copy_cross)
        rep.gate("G-L2", sorted(replaced) == want and not not_cross,
                 f"base constants replaced by an own copy (CONST-HASH class 4) {sorted(replaced)} = expected {want}; "
                 f"of them without an own envCopy cross-library copy {not_cross}")
    ok = all(rep.ok.values()) and rep.ok
    rep.lines.append(f"RESULT\t{'PASS' if ok else 'FAIL'}\t" + " ".join(f"{g}={'pass' if v else 'FAIL'}" for g, v in sorted(rep.ok.items())))
    print(rep.lines[-1])
    if report:
        with open(report, "w", encoding="utf-8") as f:
            f.write("\n".join(rep.lines) + "\n")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
