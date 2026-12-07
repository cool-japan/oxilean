#!/usr/bin/env python3
"""Wave E0 step 4c: the sealed split of the second corpus (plan D14 "Sealing G-S").

The salt is read from the environment variable OXILEAN_SEAL_SALT and from nowhere else: not from an argument,
not from a file.  The script refuses to run when the variable is missing or empty.  It never prints, stores
or hashes-for-storage the salt: the only things written are the lists and, on standard output, counts.

Rule (one documented rule, version 1):
    h(name) = first 8 bytes, big endian, of SHA-256( salt_utf8 || 0x00 || name_utf8 )
    a name is in the dev half when h(name) < p * 2^64, else in the sealed half
  - modules: name = the dotted module name (e.g. `Init.Data.Nat.Basic`), p = 0.5, every module of
    gs/modules.tsv (the split does not depend on what is measurable, so a list fix never moves a module)
  - Lean's own tests (H1): name = the path below `tests/` with `/` (e.g. `elab/10067.lean`), p = 0.3
The separator byte makes the hash input unambiguous.  Declarations follow their module.

Usage:
  OXILEAN_SEAL_SALT=... split_corpus.py --modules gs/modules.tsv --declarations gs/declarations.tsv
        [--h1-list h1/files.txt] --out-dev DIR --out-sealed DIR [--p-modules 0.5] [--p-h1 0.3]

Writes DIR_dev/{dev-modules.tsv, dev-declarations.tsv, dev-h1.txt} and DIR_sealed/{sealed-*.tsv, sealed-h1.txt}
(the orchestrator keeps the sealed directory outside every worktree).  Prints counts only: never a sealed name.
"""
import argparse
import hashlib
import os
import sys

SALT_VAR = "OXILEAN_SEAL_SALT"
TWO64 = 1 << 64


def h64(salt, name):
    d = hashlib.sha256(salt + b"\x00" + name.encode("utf-8")).digest()
    return int.from_bytes(d[:8], "big")


def is_dev(salt, name, p):
    # integer comparison: h < p * 2^64 with p given as a decimal (no float rounding of the threshold)
    num, den = p
    return h64(salt, name) * den < num * TWO64


def parse_p(text):
    from fractions import Fraction
    f = Fraction(text)
    if not (0 < f < 1):
        raise ValueError("p must be in (0,1)")
    return f.numerator, f.denominator


def write_lines(path, lines):
    tmp = path + ".tmp"
    with open(tmp, "w", encoding="utf-8", newline="\n") as fh:
        for ln in lines:
            fh.write(ln)
    os.replace(tmp, path)


def split_tsv(path, key_col, salt, p):
    """(header, dev rows, sealed rows) of a TSV; rows keep their original order."""
    dev, sealed = [], []
    with open(path, encoding="utf-8") as fh:
        header = fh.readline()
        cols = header.rstrip("\n").split("\t")
        k = cols.index(key_col)
        for line in fh:
            name = line.split("\t", k + 1)[k]
            (dev if is_dev(salt, name, p) else sealed).append(line)
    return header, dev, sealed, cols


def run(args):
    raw = os.environ.get(SALT_VAR)
    if raw is None or raw == "":
        sys.stderr.write(f"split_corpus: {SALT_VAR} is not set (or empty); refusing to run\n")
        return 3
    salt = raw.encode("utf-8")
    pm, ph = parse_p(args.p_modules), parse_p(args.p_h1)
    os.makedirs(args.out_dev, exist_ok=True)
    os.makedirs(args.out_sealed, exist_ok=True)

    header, dev_m, sealed_m, cols = split_tsv(args.modules, "module", salt, pm)
    write_lines(os.path.join(args.out_dev, "dev-modules.tsv"), [header] + dev_m)
    write_lines(os.path.join(args.out_sealed, "sealed-modules.tsv"), [header] + sealed_m)
    mi = {c: i for i, c in enumerate(cols)}
    dev_names = {ln.split("\t", 1)[0] for ln in dev_m}

    dheader, dev_d, sealed_d = None, [], []
    with open(args.declarations, encoding="utf-8") as fh:
        dheader = fh.readline()
        dcols = dheader.rstrip("\n").split("\t")
        mcol, meas = dcols.index("module"), dcols.index("measurable")
        for line in fh:
            parts = line.rstrip("\n").split("\t")
            (dev_d if parts[mcol] in dev_names else sealed_d).append(line)
    write_lines(os.path.join(args.out_dev, "dev-declarations.tsv"), [dheader] + dev_d)
    write_lines(os.path.join(args.out_sealed, "sealed-declarations.tsv"), [dheader] + sealed_d)

    def count_meas(rows):
        return sum(1 for r in rows if r.rstrip("\n").split("\t")[meas] == "1")

    def per_corpus(rows):
        out = {"init": 0, "std": 0}
        for r in rows:
            c = r.split("\t", 2)[1]
            out[c] = out.get(c, 0) + 1
        return out

    print("modules: total", len(dev_m) + len(sealed_m), "dev", len(dev_m), "sealed", len(sealed_m))
    print("dev modules per corpus:", per_corpus(dev_m), " sealed:", per_corpus(sealed_m))
    print("declaration rows: dev", len(dev_d), "sealed", len(sealed_d))
    md = count_meas(dev_d)
    print("measurable declaration rows: dev", md, "sealed", count_meas(sealed_d))
    if md < 1000:
        print("WARNING (D14): fewer than 1,000 measurable dev declarations")
    if args.h1_list:
        with open(args.h1_list, encoding="utf-8") as fh:
            names = [ln.rstrip("\n") for ln in fh if ln.strip()]
        d = [n for n in names if is_dev(salt, n, ph)]
        s = [n for n in names if not is_dev(salt, n, ph)]
        write_lines(os.path.join(args.out_dev, "dev-h1.txt"), [n + "\n" for n in d])
        write_lines(os.path.join(args.out_sealed, "sealed-h1.txt"), [n + "\n" for n in s])
        print("H1 files: total", len(names), "dev", len(d), "sealed", len(s))
    return 0


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--modules", required=True)
    ap.add_argument("--declarations", required=True)
    ap.add_argument("--h1-list")
    ap.add_argument("--out-dev", required=True)
    ap.add_argument("--out-sealed", required=True)
    ap.add_argument("--p-modules", default="1/2")
    ap.add_argument("--p-h1", default="3/10")
    args = ap.parse_args()
    try:
        return run(args)
    except Exception as e:  # never echo the message: it could carry data derived from the salt
        sys.stderr.write(f"split_corpus: failed ({type(e).__name__})\n")
        return 1


if __name__ == "__main__":
    sys.exit(main())
