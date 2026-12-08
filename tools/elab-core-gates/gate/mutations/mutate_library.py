#!/usr/bin/env python3
"""Mutation driver of the library gates (GK-4, GK-5, GK-6, GK-18).

Each mutation is a patch of the crate's source plus the gate commands that must turn red under
it. The driver never edits the source tree: it copies it (rsync, without `target/`) into
WORK/src, patches the copy, builds it with its own CARGO_TARGET_DIR (WORK/target) and runs the
commands there.

Usage:
  mutate_library.py [options] NAME...      run the named mutations (`all`: every one)
  mutate_library.py --list                 list the mutations

Options (each also read from the environment variable in brackets):
  --source DIR       the repository worktree to copy                [OXILEAN_MUT_SOURCE]
  --work DIR         the work directory (copy, target dir, caches)  [OXILEAN_MUT_WORK]
  --log-dir DIR      where NAME.log goes (default: WORK)            [OXILEAN_MUT_LOGS]
  --dump DIR         the Init library dump                          [OXILEAN_LIBRARY_DUMP]
  --headers DIR      the header probe's output (`./run.sh probe-headers`) [OXILEAN_HEADER_PROBE]
  --cargolock FILE   the cargo lock wrapper (`cargolock.sh`)        [OXILEAN_CARGOLOCK]
  --memguard FILE    the memory-guard wrapper (`memguard.sh`)       [OXILEAN_MEMGUARD]
  --cache DIR        optional: a current Init cache built by the unmutated source; the loader
                     mutations (whose patch is not in the builder) run their loader gate on it
                     instead of building one under the mutation       [OXILEAN_MUT_CACHE]
  --layered-dump DIR the layered dump of `closure_private_imports_layered` (Std's, over --dump)
                                                                    [OXILEAN_LAYERED_DUMP]
  --layered-headers DIR the header probe's output of the layered library (its
                     `gates/headers-std/headers.tsv` and the dump's own headers) [OXILEAN_LAYERED_HEADERS]

A mutation is RED when at least one of its gate commands exits non-zero, GREEN when all exit
zero; the log names the red and the green commands (`RED COMMANDS k of n`). A patch that does not
apply exactly once (PATCH MISS) or a build that fails is a failure of the driver, never a red
gate. A command stopped by the memory guard or a lock (exit 137 or 75) gives no verdict
(ENVIRONMENT): rerun the mutation. Exit code: 0 when every mutation ran and was red, 1 when one
was green, 3 on a driver failure, 75 when a mutation was stopped by the environment, 2 on a
usage error.
"""
import argparse
import os
import shutil
import subprocess
import sys
import time

TYPES = "crates/oxilean-library/src/tables/types.rs"
BUILD = "crates/oxilean-library/src/build.rs"
FORMAT = "crates/oxilean-library/src/cache/format.rs"
MODULE = "crates/oxilean-library/src/cache/module.rs"
EXPORTED = "crates/oxilean-library/src/exported.rs"
LOADER = "crates/oxilean-library/src/loader.rs"
CLOSURE = "crates/oxilean-library/src/closure.rs"
LIB = "target/release/examples/library"
HEADERS = "tools/lean-library-dump/gates/headers/headers.tsv"
HEADERS_STD = "tools/lean-library-dump/gates/headers-std/headers.tsv"


def mutations(c):
    """name -> (description, patches [(file, old, new)], gate commands). `c` holds the paths."""
    nt = [c.cargolock, "cargo", "nextest", "run", "-p", "oxilean-library", "--no-fail-fast"]
    lib = os.path.join(c.target, "release", "examples", "library")
    mg = [c.memguard, "8000"]
    init_cache = os.path.join(c.work, "cache-init")
    build_init = [["rm", "-rf", init_cache],
                  mg + [lib, "build", c.dump, init_cache, "--expected-verified", "67292"]]
    # the loader mutations: the given unmutated cache, else one built under the mutation
    loader_cache = c.cache or init_cache
    loader_build = [] if c.cache else build_init
    headers_gate = mg + [lib, "headers", loader_cache, os.path.join(c.src, HEADERS), c.headers]
    return {
        "priority_reader": (
            "GK-4: InstanceRec.priority read as 0",
            [(TYPES,
              "    /// The priority.\n    pub priority: u64,\n    /// The synthesis order.",
              "    /// The priority.\n    #[serde(deserialize_with = \"zero_u64\")]\n    pub priority: u64,\n    /// The synthesis order."),
             (TYPES, "/// `instance` (`Lean.Meta.instanceExtension`).",
              "fn zero_u64<'de, D: serde::Deserializer<'de>>(d: D) -> Result<u64, D::Error> { let _v: u64 = serde::Deserialize::deserialize(d)?; Ok(0) }\n/// `instance` (`Lean.Meta.instanceExtension`).")],
            [nt, mg + [lib, "crosscheck", c.dump]]),
        "cache_tables": (
            "GK-5: the builder writes one instance priority + 1 and drops a reducibility row",
            [(BUILD,
              "    tables.visit_refs(&mut v);\n    if let Some(e) = v.error {",
              "    for r in tables.instance.iter_mut() { r.priority += 1; }\n    tables.reducibility.pop();\n    tables.visit_refs(&mut v);\n    if let Some(e) = v.error {")],
            [nt] + build_init + [mg + [lib, "tables", c.dump, init_cache]]),
        "golden_config": (
            "GK-18: the encoding configuration changed (fixed-width integers)",
            [(FORMAT, "    .with_variable_int_encoding()\n    .with_no_limit();",
              "    .with_variable_int_encoding()\n    .with_no_limit();\nconst _UNUSED: () = ();"),
             (FORMAT, "    oxicode::encode_to_vec_with_config(v, CACHE_CONFIG)",
              "    oxicode::encode_to_vec_with_config(v, oxicode::config::standard().with_fixed_int_encoding())"),
             (FORMAT, "oxicode::decode_from_slice_with_config(bytes, CACHE_CONFIG)",
              "oxicode::decode_from_slice_with_config(bytes, oxicode::config::standard().with_fixed_int_encoding())")],
            [nt]),
        "golden_order": (
            "GK-18: two fields of a cached record swapped",
            [(MODULE,
              "    /// The installed declaration, as a one-constant record.\n    pub decl: CDecl,\n    /// `isProp` of an installed inductive type (the format has no field).\n    pub is_prop: Option<bool>,",
              "    /// `isProp` of an installed inductive type (the format has no field).\n    pub is_prop: Option<bool>,\n    /// The installed declaration, as a one-constant record.\n    pub decl: CDecl,")],
            [nt]),
        "loader_hidden_defn": (
            "GK-6: a definition whose value is hidden is served with its value",
            [(EXPORTED,
              "        ExportedForm::Axiom { is_unsafe } => Some(DeclPart::Axiom(p.common().clone(), is_unsafe)),",
              "        ExportedForm::Axiom { .. } if matches!(p, DeclPart::Defn(_)) => Some(p.clone()),\n        ExportedForm::Axiom { is_unsafe } => Some(DeclPart::Axiom(p.common().clone(), is_unsafe)),")],
            [nt] + loader_build + [headers_gate]),
        "order": (
            "GK-6: the copies of a realized theorem resolved in reverse module order",
            [(LOADER,
              "            for &r in &rows {\n                let (source, form, decl) = self.row_served(r, name)?;",
              "            for &r in rows.iter().rev() {\n                let (source, form, decl) = self.row_served(r, name)?;")],
            [nt] + loader_build + [headers_gate]),
        "closure_private_imports": (
            "GK-6: the closure follows private imports for a module importer",
            [(CLOSURE,
              "            let public = match self.plant {\n                ClosurePlant::None => i.public,",
              "            let public = match self.plant {\n                ClosurePlant::None => true,")],
            [nt] + loader_build + [headers_gate]),
        "closure_private_imports_layered": (
            "D3 planted fault closure_private_followed: the same patch, gate G-L3 (the import closure "
            "over the module tables of the layered dump and its base, no cache)",
            [(CLOSURE,
              "            let public = match self.plant {\n                ClosurePlant::None => i.public,",
              "            let public = match self.plant {\n                ClosurePlant::None => true,")],
            [mg + [lib, "closure", c.layered_dump or "-", os.path.join(c.src, HEADERS_STD),
                   c.layered_headers or "-", "--base", c.dump]]),
    }


def arg_or_env(v, env, what):
    v = v or os.environ.get(env)
    if not v:
        print("mutate_library.py: give --%s or set %s (see --help)" % (what, env), file=sys.stderr)
        sys.exit(2)
    return os.path.abspath(os.path.expanduser(v))


def run_one(c, name, spec, log_dir):
    desc, patches, cmds = spec
    log_path = os.path.join(log_dir, name + ".log")
    with open(log_path, "w") as log:
        log.write("mutation %s: %s\n" % (name, desc))
        # a fresh copy of the source for every mutation
        r = subprocess.run(["rsync", "-a", "--delete", "--exclude", "target/", "--exclude", ".git",
                            c.source.rstrip("/") + "/", c.src + "/"], capture_output=True, text=True)
        if r.returncode != 0:
            log.write("RSYNC FAILED\n%s\n" % r.stderr)
            return "driver"
        for f, old, new in patches:
            p = os.path.join(c.src, f)
            cur = open(p).read()
            if cur.count(old) != 1:
                log.write("PATCH MISS %s (%d occurrences)\n" % (f, cur.count(old)))
                return "driver"
            open(p, "w").write(cur.replace(old, new))
        env = dict(os.environ, CARGO_BUILD_JOBS="3", CARGO_TARGET_DIR=c.target)
        builds = [[c.cargolock, "cargo", "nextest", "run", "-p", "oxilean-library", "--no-run"],
                  [c.cargolock, "cargo", "build", "--release", "-p", "oxilean-library", "--examples"]]
        for b in builds:
            t = time.time()
            r = subprocess.run(b, cwd=c.src, env=env, capture_output=True, text=True)
            out = [l for l in (r.stdout + r.stderr).splitlines() if "lints.cargo" not in l]
            log.write("$ %s\nrc=%d (%.0f s)\n%s\n\n" % (" ".join(b), r.returncode, time.time() - t,
                                                       "\n".join(out[-100:])))
            if r.returncode != 0:
                log.write("BUILD FAILED\n")
                return "driver"
        red = []
        green = []
        for cmd in cmds:
            t = time.time()
            r = subprocess.run(cmd, cwd=c.src, env=env, capture_output=True, text=True)
            out = [l for l in (r.stdout + r.stderr).splitlines() if "lints.cargo" not in l]
            log.write("$ %s\nrc=%d (%.0f s)\n%s\n\n" % (" ".join(cmd), r.returncode, time.time() - t,
                                                       "\n".join(out[-100:])))
            log.flush()
            if cmd[0] == "rm":
                continue
            if r.returncode in (75, 137):
                # the memory guard or a lock stopped the command: no verdict of the gate
                log.write("ENVIRONMENT exit %d: the guard or a lock stopped the command; rerun\n"
                          % r.returncode)
                return "environment"
            if r.returncode != 0:
                red.append(" ".join(os.path.basename(x) for x in cmd[:6]))
            else:
                green.append(" ".join(os.path.basename(x) for x in cmd[:6]))
        verdict = "red" if red else "green"
        log.write("RED COMMANDS %d of %d: %s\n" % (len(red), len(red) + len(green), "; ".join(red)))
        if green:
            log.write("GREEN COMMANDS: %s\n" % "; ".join(green))
        log.write("VERDICT %s %s\n" % (verdict.upper(), "; ".join(red)))
        return verdict


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("names", nargs="*")
    ap.add_argument("--list", action="store_true")
    for o in ("source", "work", "log-dir", "dump", "headers", "cargolock", "memguard", "cache",
              "layered-dump", "layered-headers"):
        ap.add_argument("--" + o)
    a = ap.parse_args()
    if a.list:
        class P:  # placeholder paths, for the listing only
            source = work = src = target = dump = headers = cargolock = memguard = "."
            cache = layered_dump = layered_headers = None
        for n, (d, _, _) in mutations(P).items():
            print("%-24s %s" % (n, d))
        return 0
    if not a.names:
        ap.print_help()
        return 2

    class C:
        pass
    c = C()
    c.source = arg_or_env(a.source, "OXILEAN_MUT_SOURCE", "source")
    c.work = arg_or_env(a.work, "OXILEAN_MUT_WORK", "work")
    c.dump = arg_or_env(a.dump, "OXILEAN_LIBRARY_DUMP", "dump")
    c.headers = arg_or_env(a.headers, "OXILEAN_HEADER_PROBE", "headers")
    c.cargolock = arg_or_env(a.cargolock, "OXILEAN_CARGOLOCK", "cargolock")
    c.memguard = arg_or_env(a.memguard, "OXILEAN_MEMGUARD", "memguard")
    cache = a.cache or os.environ.get("OXILEAN_MUT_CACHE")
    c.cache = os.path.abspath(os.path.expanduser(cache)) if cache else None
    for attr, opt, env in (("layered_dump", a.layered_dump, "OXILEAN_LAYERED_DUMP"),
                           ("layered_headers", a.layered_headers, "OXILEAN_LAYERED_HEADERS")):
        v = opt or os.environ.get(env)
        setattr(c, attr, os.path.abspath(os.path.expanduser(v)) if v else None)
    log_dir = os.path.abspath(os.path.expanduser(a.log_dir or os.environ.get("OXILEAN_MUT_LOGS") or c.work))
    c.src = os.path.join(c.work, "src")
    c.target = os.path.join(c.work, "target")
    os.makedirs(c.src, exist_ok=True)
    os.makedirs(log_dir, exist_ok=True)
    table = mutations(c)
    names = list(table) if a.names == ["all"] else a.names
    for n in names:
        if n not in table:
            print("unknown mutation %s (--list)" % n, file=sys.stderr)
            return 2
    verdicts = {}
    for n in names:
        verdicts[n] = run_one(c, n, table[n], log_dir)
        print("%s: %s" % (n, verdicts[n].upper()), flush=True)
    if any(v == "driver" for v in verdicts.values()):
        return 3
    if any(v == "environment" for v in verdicts.values()):
        return 75
    return 0 if all(v == "red" for v in verdicts.values()) else 1


if __name__ == "__main__":
    sys.exit(main())
