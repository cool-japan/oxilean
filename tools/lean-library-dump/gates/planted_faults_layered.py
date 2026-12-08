#!/usr/bin/env python3
"""planted_faults_layered.py: the planted faults of a layered dump's own gates (RECORDS.md section 3):
each fault is planted in a copy of the dump (made of links; changed files are real) or of the
gate's inputs, and the named gate must turn red.
usage: planted_faults_layered.py GATE_DIR DUMP_DIR BASE_DUMP BASE_GATE WORK_DIR --olean-rows FILE
                                 --header-modules FILE --expected JSON [--only NAME,…]
  GATE_DIR     the layered dump's gate (expected-modules.txt, expected-layering.json, const-hash/)
  BASE_DUMP    the base's dump directory; BASE_GATE its gate (const-hash/, expected-tables.*.tsv)
  --olean-rows, --header-modules, --expected: as check_layered.py
Faults:
  ref_into_no_library      one instance record's `globalName` redirected to a new name record (appended
                           to the extra pool) that neither export declares        -> G-2 (check_dump.py)
  base_pin_wrong           one hex digit of `manifest_sha256` in bases.tsv          -> G-L1 (e)
  self_as_base             the gates given the dump itself as its base              -> G-L2
  module_wrong_root        one `module` row's `module` replaced by the name index of a base module
                           taken from an `imports` entry                          -> G-L1 (c), (d)
  modules_txt_base_module  one base module appended to modules.txt                  -> G-L1 (a), (b)
  base_list_shortened      the gates given a copy of the base whose modules.txt lacks its last line
                                                                                   -> G-L1 (a), (e)
  cross_copy_dropped       the `envCopy` constant_copy row of a base constant the dump's environment
                           resolves to an own copy (expected-layering.json's replaced names) removed
                                                                                   -> CONST-HASH, G-L2
  first_flag_flipped       `first` of one cross-library `constant` row set to true  -> G-L1 (f)
  g1b_row_changed          one base-module row of the canonical probe's expected-tables.private.tsv
                           changed by one (a copy of the gate)                     -> G-1b (check_g1b.py)
The ninth fault of the design, closure_private_followed, is a code mutation of oxilean-library
(tools/elab-core-gates/gate/mutations/mutate_library.py) against G-L3; it is run with the Rust gate, not here.
Exit 0 when every fault is caught, 1 otherwise.
"""
import json
import os
import shutil
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import dumpfiles  # noqa: E402
from planted_faults import mirror, rewrite, first_only, edit_json  # noqa: E402

HERE = os.path.dirname(os.path.abspath(__file__))


def py(script, *args):
    r = subprocess.run([sys.executable, "-I", os.path.join(HERE, script)] + list(args), capture_output=True, text=True)
    return r.returncode, r.stdout + r.stderr


def fails_of(out, gate):
    return [l for l in out.splitlines() if l.startswith("FAIL\t" + gate)]


def name_comps(dump, level="private"):
    comps = [[]]
    for path in (dumpfiles.export_file(dump, level), dumpfiles.extra_file(dump, level)):
        with open(path, encoding="utf-8") as f:
            for line in f:
                if line.startswith('{"in"'):
                    j = json.loads(line)
                    comps.append(comps[j["str"]["pre"]] + [j["str"]["str"]] if "str" in j else comps[j["num"]["pre"]] + [j["num"]["i"]])
    return comps


def main() -> int:
    args = sys.argv[1:]

    def opt(flag):
        if flag in args:
            i = args.index(flag)
            v = args[i + 1]
            del args[i:i + 2]
            return v
        return None
    olean = opt("--olean-rows")
    hdr = opt("--header-modules")
    expected = opt("--expected")
    only = opt("--only")
    if len(args) != 5 or not olean or not hdr or not expected:
        print(__doc__, file=sys.stderr)
        return 2
    gate, dump, bdump, bgate, work_root = args
    os.makedirs(work_root, exist_ok=True)
    expmods = os.path.join(gate, "expected-modules.txt")
    explayer = os.path.join(gate, "expected-layering.json")

    def layered(work, base=bdump, extra=()):
        return py("check_layered.py", work, "--base", base, "--header-modules", hdr, "--expected-modules", expmods,
                  "--olean-rows", olean, "--expected", expected, *extra)

    def const_hash(work):
        return py("check_const_hash.py", "--export", dumpfiles.export_file(work, "private"),
                  "--lean-hash", os.path.join(gate, "const-hash", "private.tsv"),
                  "--excluded", os.path.join(gate, "excluded-unsafe.tsv"),
                  "--out", os.path.join(work, ".ch"), "--base-hash", os.path.join(bgate, "const-hash", "private.tsv"),
                  "--extra", dumpfiles.extra_file(work, "private"),
                  "--copies", os.path.join(work, "tables.private", "constant_copy.jsonl"),
                  "--expected-layering", explayer, "--level", "private")

    results = []

    def record(name, gate_name, caught, planted, failing):
        results.append(caught)
        print(f"{'CAUGHT' if caught else 'MISSED'}\t{name}\t{gate_name}\tplanted: {planted[:1]}\tfailing: "
              + " | ".join(l[:240] for l in failing[:3]), flush=True)

    def want(name):
        return only is None or name in only.split(",")

    # ref_into_no_library
    if want("ref_into_no_library"):
        w = os.path.join(work_root, "ref_into_no_library")
        mirror(dump, w)
        n_names = len(name_comps(dump))
        extra_rel = os.path.relpath(dumpfiles.extra_file(w, "private"), w)

        def app(i, line, changed):
            return line
        rewrite(w, extra_rel, app)
        with open(os.path.join(w, extra_rel), "a", encoding="utf-8") as f:
            f.write(json.dumps({"in": n_names, "str": {"pre": 0, "str": "plantedNoLibrary"}}, separators=(",", ":")) + "\n")

        def redirect(j):
            j["globalName"] = n_names
        ch = rewrite(w, "tables.private/instance.jsonl",
                     first_only(lambda l: '"globalName":null' not in l, edit_json(redirect)))
        rc, out = py("check_dump.py", gate, w, "--level", "private", "--out-dir", os.path.join(w, ".out"), "--base", bdump)
        f = fails_of(out, "G-2")
        record("ref_into_no_library", "G-2", rc == 1 and bool(f) and bool(ch), ch, f)
        shutil.rmtree(w)
    # base_pin_wrong
    if want("base_pin_wrong"):
        w = os.path.join(work_root, "base_pin_wrong")
        mirror(dump, w)

        def flip(i, line, changed):
            if i == 1:
                p = line.rstrip("\n").split("\t")
                p[3] = ("0" if p[3][0] != "0" else "1") + p[3][1:]
                changed.append(f"bases.tsv line 2 manifest_sha256 -> {p[3][:12]}")
                return "\t".join(p) + "\n"
            return line
        ch = rewrite(w, "bases.tsv", flip)
        rc, out = layered(w)
        f = [l for l in fails_of(out, "G-L1") if "(e)" in l]
        record("base_pin_wrong", "G-L1 (e)", rc == 1 and bool(f) and bool(ch), ch, f)
        shutil.rmtree(w)
    # self_as_base
    if want("self_as_base"):
        rc, out = layered(dump, base=dump)
        f = fails_of(out, "G-L2")
        record("self_as_base", "G-L2", rc == 1 and bool(f), ["--base given the dump itself"], f)
    # module_wrong_root
    if want("module_wrong_root"):
        w = os.path.join(work_root, "module_wrong_root")
        mirror(dump, w)

        def wrong(j):
            j["module"] = j["imports"][0]["module"]
        ch = rewrite(w, "tables.private/module.jsonl",
                     first_only(lambda l: '"imports":[{' in l, edit_json(wrong)))
        rc, out = layered(w)
        f = [l for l in fails_of(out, "G-L1") if "(c)" in l or "(d)" in l]
        record("module_wrong_root", "G-L1 (c)", rc == 1 and any("(c)" in l for l in f) and bool(ch), ch, f)
        shutil.rmtree(w)
    # modules_txt_base_module
    if want("modules_txt_base_module"):
        w = os.path.join(work_root, "modules_txt_base_module")
        mirror(dump, w)
        with open(os.path.join(bdump, "modules.txt"), encoding="utf-8") as fb:
            last_base = [x for x in fb if x.strip()][-1]
        rewrite(w, "modules.txt", lambda i, line, changed: line)
        with open(os.path.join(w, "modules.txt"), "a", encoding="utf-8") as fo:
            fo.write(last_base)
        rc, out = layered(w)
        f = [l for l in fails_of(out, "G-L1") if "(a)" in l or "(b)" in l]
        record("modules_txt_base_module", "G-L1 (a), (b)", rc == 1 and any("(a)" in l for l in f) and any("(b)" in l for l in f),
               [f"appended {last_base.strip()}"], f)
        shutil.rmtree(w)
    # base_list_shortened
    if want("base_list_shortened"):
        wb = os.path.join(work_root, "base_list_shortened.base")
        mirror(bdump, wb)

        def drop_last(n):
            def fn(i, line, changed):
                if i == n - 1:
                    changed.append(line.strip())
                    return None
                return line
            return fn
        with open(os.path.join(bdump, "modules.txt"), encoding="utf-8") as fb:
            nb = sum(1 for x in fb if x.strip())
        ch = rewrite(wb, "modules.txt", drop_last(nb))
        rc, out = layered(dump, base=wb)
        f = fails_of(out, "G-L1")
        record("base_list_shortened", "G-L1 (a), (e)", rc == 1 and any("(a)" in l for l in f) and any("(e)" in l for l in f),
               ch, f)
        shutil.rmtree(wb)
    # cross_copy_dropped
    if want("cross_copy_dropped"):
        w = os.path.join(work_root, "cross_copy_dropped")
        mirror(dump, w)
        replaced = [x["name"] for x in json.load(open(explayer, encoding="utf-8"))["private"]["replaced"]]
        comps = name_comps(dump)

        def is_target(line):
            j = json.loads(line)
            return j["envCopy"] and ".".join(str(c) for c in comps[j["name"]]) in replaced
        ch = rewrite(w, "tables.private/constant_copy.jsonl", first_only(is_target, lambda l: None))
        rc1, out1 = const_hash(w)
        rc2, out2 = layered(w, extra=("--const-hash-diffs", os.path.join(w, ".ch.diffs.tsv"), "--expected-layering", explayer))
        f = [l for l in out1.splitlines() if l.startswith("LAYERING") or l.startswith("CONST-HASH")] + fails_of(out2, "G-L2")
        record("cross_copy_dropped", "CONST-HASH, G-L2", bool(ch) and rc1 == 1 and "CONST-HASH FAIL" in out1
               and rc2 == 1 and bool(fails_of(out2, "G-L2")), ch, f)
        shutil.rmtree(w)
    # first_flag_flipped
    if want("first_flag_flipped"):
        w = os.path.join(work_root, "first_flag_flipped")
        mirror(dump, w)

        def setfirst(j):
            j["first"] = True
        ch = rewrite(w, "tables.private/constant.jsonl", first_only(lambda l: '"first":false' in l, edit_json(setfirst)))
        rc, out = layered(w)
        f = [l for l in fails_of(out, "G-L1") if "(f)" in l]
        record("first_flag_flipped", "G-L1 (f)", rc == 1 and bool(f) and bool(ch), ch, f)
        shutil.rmtree(w)
    # g1b_row_changed
    if want("g1b_row_changed"):
        w = os.path.join(work_root, "g1b_row_changed")
        if os.path.isdir(w):
            shutil.rmtree(w)
        os.makedirs(w)
        with open(os.path.join(bdump, "modules.txt"), encoding="utf-8") as fb:
            bmods = {x.strip() for x in fb if x.strip()}
        for lvl in ("private", "exported", "server"):
            os.symlink(os.path.join(os.path.abspath(gate), f"expected-tables.{lvl}.tsv"), os.path.join(w, f"expected-tables.{lvl}.tsv"))
        ch = []

        def bump(i, line, changed):
            p = line.rstrip("\n").split("\t")
            if i > 0 and not changed and len(p) > 4 and p[2] in bmods:
                p[4] = str(int(p[4]) + 1)
                changed.append("\t".join(p))
                return "\t".join(p) + "\n"
            return line
        ch = rewrite(w, "expected-tables.private.tsv", bump)
        rc, out = py("check_g1b.py", w, bgate, os.path.join(bdump, "modules.txt"))
        f = [l for l in out.splitlines() if l.startswith("FAIL")]
        record("g1b_row_changed", "G-1b", rc == 1 and bool(f) and bool(ch), ch, f)
        shutil.rmtree(w)
    ok = all(results) and bool(results)
    print(f"RESULT\t{'PASS' if ok else 'FAIL'}\t{sum(results)} of {len(results)} caught")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
