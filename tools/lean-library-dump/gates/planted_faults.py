#!/usr/bin/env python3
"""Gate G-6: plant one fault in a copy of the private-level dump and show that the named gate
catches it (check_dump.py exits 1 and the named gate reports FAIL).

usage: planted_faults.py GATE_DIR DUMP_DIR WORK_DIR [RUN2_DIR] [--base DUMP_DIR]… [--base-gate GATE_DIR]…
--base / --base-gate: DUMP_DIR is a layered dump (RECORDS.md section 3); every gate is run with the
bases (check_dump.py, check_table_values.py and check_docs.py `--base`; check_const_hash.py with the
base gate's hash file, the extra pool and the constant copies). A fault whose target does not occur in
the dump (no record to change) is the named outcome NO_TARGET with its count, not a catch.

Faults (each in WORK_DIR/<fault>/, unchanged files are symbolic links to DUMP_DIR, except where a
real copy is said):
  instance_dropped       one record removed from tables.private/instance.jsonl        -> G-1
  reducibility_changed   one reducibility record's status changed                     -> G-1
  constant_missing       one declaration line removed from <root>.ndjson              -> G-4
  mdata_stripped         one `mdata` expression record replaced by its inner expression -> G-7
  ref_out_of_range       one instance record's `globalName` index beyond the pool      -> G-2
  exposed_body_extra     (real copy of the dump, --level both) one visibility row of a
                         constant without a private body set to `exposed`             -> G-3
  option_removed         one row removed from tables.private/option.jsonl            -> G-1 (GK-13)
  binder_info_flipped    one `implicit` forallE record of <root>.ndjson made `default`  -> CONST-HASH
                         (check_const_hash.py against the probe's hash file, GK-2)
  determinism_byte       (needs RUN2_DIR) one byte of one file of the second run changed
                         (a copy)                                                    -> G-5
  structure_binder_info  every structure field whose binderInfo is not `default` written as
                         `default` (tables.private/structure.jsonl; the verifier's R2b) -> VALUES
                         (check_table_values.py against GATE_DIR/values), check_dump.py green
  instance_rows_swapped  two adjacent instance rows of one module swapped (lines, `pos`
                         kept with its record)                                         -> VALUES,
                         check_dump.py green
  inherit_doc_dropped    one `inherit_doc` row removed (tables.private)               -> DOCS
                         (check_docs.py against GATE_DIR/values)
  scoped_instance_ns_changed  the namespace of one scoped instance row changed
                         (tables.private)                                            -> STATE
                         (check_table_values.py's scoped-instance activation check)
  namespace_row_dropped  the only `namespace` row of one namespace removed           -> STATE
                         (check_table_values.py against `getNamespaces`)
  server_congr_kind_flipped  the first argument kind of one `congr_kinds` row changed
                         (tables.server)                                             -> VALUES server
  exported_constant_kind_flipped  one exported `constant` row of kind `thm` written as `axiom`
                         (tables.exported)                                           -> VALUES exported
  server_doc_changed     one `doc_string` text changed (tables.server)               -> DOCS server
  docs_manual_root_wrong no file changed; check_docs.py given another manual root than the probe
                         used (probe-logs/docs-private.out)                          -> DOCS
Exit 0 when every fault that has a target is caught by its gate.
"""
import collections
import json
import os
import shutil
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import dumpfiles  # noqa: E402

HERE = os.path.dirname(os.path.abspath(__file__))


def mirror(dump, work, copy=False):
    """WORK as links to DUMP's files (or, with copy, as real copies)."""
    if os.path.isdir(work):
        shutil.rmtree(work)
    os.makedirs(work)
    for root, dirs, files in os.walk(dump):
        rel = os.path.relpath(root, dump)
        if rel.split(os.sep)[0] == "logs":
            continue
        os.makedirs(os.path.join(work, rel), exist_ok=True)
        for fn in files:
            src = os.path.join(root, fn)
            dst = os.path.join(work, rel, fn)
            if copy:
                shutil.copyfile(src, dst)
            else:
                os.symlink(src, dst)


def rewrite(work, rel, fn):
    """Replace the link `rel` by a real file, passing each line through fn(index, line) -> line|None."""
    dst = os.path.join(work, rel)
    src = os.path.realpath(dst)
    if src == os.path.abspath(dst):  # a real copy: read it from a temporary name
        tmp = dst + ".orig"
        os.rename(dst, tmp)
        src = tmp
    else:
        os.unlink(dst)
    changed = []
    with open(src, encoding="utf-8") as fi, open(dst, "w", encoding="utf-8") as fo:
        for i, line in enumerate(fi):
            out = fn(i, line, changed)
            if out is not None:
                fo.write(out)
    return changed


def first_only(pred, transform):
    def fn(i, line, changed):
        if not changed and pred(line):
            changed.append(line.strip()[:200])
            return transform(line)
        return line
    return fn


def fault_instance(work):
    return rewrite(work, "tables.private/instance.jsonl",
                   first_only(lambda l: '"scope":"global"' in l, lambda l: None))


def fault_reducibility(work):
    def tr(line):
        j = json.loads(line)
        j["status"] = "irreducible" if j["status"] != "irreducible" else "reducible"
        return json.dumps(j, separators=(",", ":"), ensure_ascii=False) + "\n"
    return rewrite(work, "tables.private/reducibility.jsonl",
                   first_only(lambda l: '"ext":"core"' in l, tr))


def fault_constant(work):
    return rewrite(work, dumpfiles.export_rel(work, "private"),
                   first_only(lambda l: l.startswith('{"thm"'), lambda l: None))


def fault_mdata(work):
    # the replaced record takes the inner expression's record (kept in memory by index)
    by_idx = {}

    def fn(i, line, changed):
        j = json.loads(line) if line.startswith('{"') and '"ie"' in line else None
        if j is not None and "ie" in j:
            by_idx[j["ie"]] = j
            if not changed and "mdata" in j:
                inner = dict(by_idx[j["mdata"]["expr"]])
                inner["ie"] = j["ie"]
                changed.append(line.strip()[:200])
                return json.dumps(inner, separators=(",", ":"), ensure_ascii=False, sort_keys=True) + "\n"
        return line
    return rewrite(work, dumpfiles.export_rel(work, "private"), fn)


def fault_ref_range(work):
    def tr(line):
        j = json.loads(line)
        j["globalName"] = 10 ** 9
        return json.dumps(j, separators=(",", ":"), ensure_ascii=False) + "\n"
    return rewrite(work, "tables.private/instance.jsonl",
                   first_only(lambda l: '"globalName":null' not in l, tr))


def fault_exposed(work):
    def tr(line):
        j = json.loads(line)
        j["value"] = "exposed"
        return json.dumps(j, separators=(",", ":"), ensure_ascii=False) + "\n"
    return rewrite(work, "tables.exported/visibility.jsonl",
                   first_only(lambda l: '"kind":"induct"' in l and '"visible":true' in l, tr))


def fault_option(work):
    return rewrite(work, "tables.private/option.jsonl", first_only(lambda l: True, lambda l: None))


def fault_binder(work):
    return rewrite(work, dumpfiles.export_rel(work, "private"),
                   first_only(lambda l: l.startswith('{"forallE"') and '"binderInfo":"implicit"' in l,
                              lambda l: l.replace('"binderInfo":"implicit"', '"binderInfo":"default"', 1)))


def fault_determinism(work):
    def fn(i, line, changed):
        if i == 0:
            changed.append("first byte of modules.txt")
            return ("X" if line[0] != "X" else "Y") + line[1:]
        return line
    return rewrite(work, "modules.txt", fn)


def fault_structure_binder(work):
    def fn(i, line, changed):
        j = json.loads(line)
        n = 0
        for fi in j["fieldInfo"]:
            if fi["binderInfo"] != "default":
                fi["binderInfo"] = "default"
                n += 1
        if n:
            changed.append(f"structure {j['name']}: {n} fields")
            return json.dumps(j, separators=(",", ":"), ensure_ascii=False) + "\n"
        return line
    changed = rewrite(work, "tables.private/structure.jsonl", fn)
    fields = sum(int(c.split(": ")[1].split()[0]) for c in changed)
    return [f"{fields} fields in {len(changed)} structures"] + changed


def fault_instance_swap(work):
    rel = "tables.private/instance.jsonl"
    dst = os.path.join(work, rel)
    with open(os.path.realpath(dst), encoding="utf-8") as f:
        lines = f.readlines()
    changed = []
    for k in range(len(lines) - 1):
        if json.loads(lines[k])["module"] == json.loads(lines[k + 1])["module"]:
            lines[k], lines[k + 1] = lines[k + 1], lines[k]
            changed.append(f"lines {k + 1} and {k + 2}: {lines[k + 1].strip()[:120]}")
            break
    os.unlink(dst)
    with open(dst, "w", encoding="utf-8") as f:
        f.writelines(lines)
    return changed


def fault_inherit_doc(work):
    return rewrite(work, "tables.private/inherit_doc.jsonl", first_only(lambda l: True, lambda l: None))


def edit_json(fn):
    def tr(line):
        j = json.loads(line)
        fn(j)
        return json.dumps(j, separators=(",", ":"), ensure_ascii=False, sort_keys=True) + "\n"
    return tr


def fault_scoped_ns(work):
    def move(j):
        j["ns"] = j["module"]  # another name of the pool: the module's
    return rewrite(work, "tables.private/instance.jsonl",
                   first_only(lambda l: '"scope":"scoped"' in l, edit_json(move)))


def fault_namespace(work):
    rel = os.path.join(work, "tables.private/namespace.jsonl")
    with open(rel, encoding="utf-8") as f:
        counts = collections.Counter(json.loads(l)["name"] for l in f)
    once = next(n for n, c in counts.items() if c == 1)
    return rewrite(work, "tables.private/namespace.jsonl",
                   first_only(lambda l: json.loads(l)["name"] == once, lambda l: None))


def fault_server_congr(work):
    def flip(j):
        j["kinds"][0] = "eq" if j["kinds"][0] != "eq" else "fixed"
    return rewrite(work, "tables.server/congr_kinds.jsonl", first_only(lambda l: True, edit_json(flip)))


def fault_exported_kind(work):
    def flip(j):
        j["kind"] = "axiom"
    return rewrite(work, "tables.exported/constant.jsonl",
                   first_only(lambda l: '"kind":"thm"' in l, edit_json(flip)))


def fault_server_doc(work):
    def edit(j):
        j["doc"] = j["doc"] + " (planted)"
    return rewrite(work, "tables.server/doc_string.jsonl", first_only(lambda l: True, edit_json(edit)))


def fault_none(work):
    return ["no file changed: check_docs.py run with the manual root https://example.invalid/manual/"]


BASES = []
BASE_GATES = []


def base_args():
    return [x for b in BASES for x in ("--base", b)]


def run_check_dump(gate, work, level, report):
    r = subprocess.run([sys.executable, "-I", os.path.join(HERE, "check_dump.py"), gate, work,
                        "--level", level, "--report", report, "--out-dir", os.path.join(work, ".out")] + base_args(),
                       capture_output=True, text=True)
    return r.returncode, [l for l in r.stdout.splitlines() if l.startswith("FAIL\t")]


# (name, plant, gate, how): how = (kind, arg)
FAULTS = [("instance_dropped", fault_instance, "G-1", ("dump", "private")),
          ("reducibility_changed", fault_reducibility, "G-1", ("dump", "private")),
          ("constant_missing", fault_constant, "G-4", ("dump", "private")),
          ("mdata_stripped", fault_mdata, "G-7", ("dump", "private")),
          ("ref_out_of_range", fault_ref_range, "G-2", ("dump", "private")),
          ("exposed_body_extra", fault_exposed, "G-3", ("dump-copy", "both")),
          ("option_removed", fault_option, "G-1", ("dump", "private")),
          ("binder_info_flipped", fault_binder, "CONST-HASH", ("hash", "private")),
          ("determinism_byte", fault_determinism, "G-5", ("determinism", None)),
          ("structure_binder_info", fault_structure_binder, "VALUES", ("values", "private")),
          ("instance_rows_swapped", fault_instance_swap, "VALUES", ("values", "private")),
          ("inherit_doc_dropped", fault_inherit_doc, "DOCS", ("docs", "private")),
          ("scoped_instance_ns_changed", fault_scoped_ns, "STATE", ("state", "private")),
          ("namespace_row_dropped", fault_namespace, "STATE", ("state", "private")),
          ("server_congr_kind_flipped", fault_server_congr, "VALUES", ("values-any", "server")),
          ("exported_constant_kind_flipped", fault_exported_kind, "VALUES", ("values-any", "exported")),
          ("server_doc_changed", fault_server_doc, "DOCS", ("docs", "server")),
          ("docs_manual_root_wrong", fault_none, "DOCS", ("docs-root", "private"))]


def main() -> int:
    argv = sys.argv[1:]
    while "--base" in argv:
        i = argv.index("--base"); BASES.append(argv[i + 1]); del argv[i:i + 2]
    while "--base-gate" in argv:
        i = argv.index("--base-gate"); BASE_GATES.append(argv[i + 1]); del argv[i:i + 2]
    if len(argv) not in (3, 4) or len(BASES) != len(BASE_GATES):
        print(__doc__, file=sys.stderr)
        return 64
    gate, dump, work_root = argv[0:3]
    run2 = argv[3] if len(argv) == 4 else None
    no_target = []
    os.makedirs(work_root, exist_ok=True)
    all_caught = True
    for name, plant, gate_name, (how, level) in FAULTS:
        work = os.path.join(work_root, name)
        if how == "determinism":
            if run2 is None:
                print(f"SKIPPED\t{name}\tno RUN2_DIR given", flush=True)
                all_caught = False
                continue
            mirror(run2, work)
        else:
            mirror(dump, work, copy=(how == "dump-copy"))
        changed = plant(work)
        report = os.path.join(work_root, f"{name}.report.txt")
        if not changed:
            no_target.append(name)
            print(f"NO_TARGET\t{name}\t{gate_name}\tthe dump has no record this fault changes", flush=True)
            shutil.rmtree(work)
            continue
        if how in ("dump", "dump-copy"):
            rc, fails = run_check_dump(gate, work, level, report)
            caught = rc == 1 and any(l.split("\t")[1] == gate_name for l in fails)
        elif how == "hash":
            r = subprocess.run([sys.executable, "-I", os.path.join(HERE, "check_const_hash.py"),
                                "--export", dumpfiles.export_file(work, "private"),
                                "--lean-hash", os.path.join(gate, "const-hash", "private.tsv"),
                                "--excluded", os.path.join(gate, "excluded-unsafe.tsv"),
                                "--out", os.path.join(work_root, name)]
                               + [x for bg in BASE_GATES for x in ("--base-hash", os.path.join(bg, "const-hash", "private.tsv"))]
                               + (["--extra", dumpfiles.extra_file(work, "private"),
                                   "--copies", os.path.join(work, "tables.private", "constant_copy.jsonl")] if BASES else []),
                               capture_output=True, text=True)
            fails = [l for l in r.stdout.splitlines() if l.startswith("  diff")]
            with open(report, "w", encoding="utf-8") as f:
                f.write(r.stdout)
            caught = r.returncode == 1 and "CONST-HASH FAIL" in r.stdout and len(fails) > 0
        elif how in ("values", "values-any", "state", "docs", "docs-root"):
            script = "check_docs.py" if how.startswith("docs") else "check_table_values.py"
            extra = ["--manual-root", "https://example.invalid/manual/"] if how == "docs-root" else []
            r = subprocess.run([sys.executable, "-I", os.path.join(HERE, script), work,
                                os.path.join(gate, "values"), level] + extra + base_args(), capture_output=True, text=True)
            fails = [l for l in r.stdout.splitlines() if "differing" in l and not l.endswith(" 0 differing")
                     and " 0 differing;" not in l]
            word = "DOCS FAIL" if how.startswith("docs") else "VALUES FAIL"
            caught_here = r.returncode == 1 and word in r.stdout
            if how == "state":
                st = [l for l in r.stdout.splitlines() if "STATE" in l]
                fails = st + fails
                def red(l):
                    if "STATE scoped instances" in l:
                        return not l.rstrip().endswith("differing 0")
                    if "STATE namespaces" in l:
                        return not ("only in getNamespaces 0 " in l and "only in the dump 0 " in l)
                    return False
                caught_here = caught_here and any(red(l) for l in st)
            if how == "docs-root":
                fails = [l for l in r.stdout.splitlines() if l.startswith("FAIL manual root")] + fails
                caught_here = caught_here and any(l.startswith("FAIL manual root") for l in r.stdout.splitlines())
            if how == "values":
                # the value gate's point: check_dump.py does not see these faults
                rc2, fails2 = run_check_dump(gate, work, level, report + ".check_dump")
                caught_here = caught_here and rc2 == 0
                fails.append(f"check_dump.py exit {rc2} (green expected) {fails2[:2]}")
            with open(report, "w", encoding="utf-8") as f:
                f.write(r.stdout)
            caught = caught_here
        else:
            r = subprocess.run([sys.executable, "-I", os.path.join(HERE, "check_determinism.py"), dump, work],
                               capture_output=True, text=True)
            fails = [l for l in r.stdout.splitlines() if l.startswith("FAIL")]
            with open(report, "w", encoding="utf-8") as f:
                f.write(r.stdout)
            caught = r.returncode == 1 and len(fails) > 0
        all_caught &= caught
        print(f"{'CAUGHT' if caught else 'MISSED'}\t{name}\t{gate_name}\tplanted: {changed[:1]}\tfailing: "
              + " | ".join(l[:240] for l in fails[:3]), flush=True)
        shutil.rmtree(work)
    print(f"NO_TARGET_COUNT\t{len(no_target)}\t{no_target}")
    print("RESULT\t" + ("PASS" if all_caught else "FAIL"))
    return 0 if all_caught else 1


if __name__ == "__main__":
    sys.exit(main())
