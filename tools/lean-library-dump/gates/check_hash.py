#!/usr/bin/env python3
"""G-2 (wave E0): check the hash vectors of `librarydump hash-vectors`.

Usage: check_hash.py --vectors FILE [--second FILE] --init-constants TSV --texts JSONL [--report FILE]

Checks:
  names    every distinct name of `init-constants.tsv` (part 1b) has a `name` row;
  texts    every text of the texts file has a `string` row;
  repeat   a second run (`--second`) is byte-identical;
  port     an independent Python port of the hash functions, written from the C and Lean sources
           cited below, gives every value of the kinds it covers (string, name, mix64, mix32, nat,
           literal_nat, int, bool, option_nat, prod_nat, list_nat, array_nat, array_name).

Sources of the port (Lean 4.37.0-rc1):
  MurmurHash64A          src/runtime/hash.cpp:15-55 (m = 0xc6a4a7935bd1e995, r = 47,
                         h = seed ^ (len * m); 8-byte little-endian blocks; tail bytes data[6..0]
                         XORed at shifts 48..0, then h *= m only when len & 7 != 0; final
                         h ^= h >> r; h *= m; h ^= h >> r)
  String.hash            src/runtime/object.cpp:2599-2603 (lean_string_hash: seed 11, length =
                         byte size without the terminating NUL)
  mixHash                src/include/lean/lean.h:2415-2423 (lean_uint64_mix_hash)
  mixHash32              src/include/lean/lean.h:2425-2432 (lean_uint32_mix_hash)
  Literal.natHash        src/include/lean/lean.h:1889 and src/runtime/mpz.cpp:22-34 (hash_digits:
                         64-bit words, low first; w0 if one word, else mix(... mix(w0, w1) ..., wk))
  Name.hash              src/Init/Prelude.lean:4910-4917 (anonymous 1723; str: mixHash p (hash s);
                         num: mixHash p (v if v < 2^64 else 17))
  Hashable instances     src/Init/Data/Hashable.lean:15-68 (Nat: UInt64.ofNat = n mod 2^64;
                         product: mixHash; Bool: 11/13; Option: none 11, some a: mixHash (hash a) 13;
                         List/Array: foldl mixHash from 7; Int: ofNat n -> 2n, negSucc n -> 2n+1)
"""
import argparse
import hashlib
import json
import sys

M64 = (1 << 64) - 1
M32 = (1 << 32) - 1
MUL = 0xC6A4A7935BD1E995


def murmur64a(data: bytes, seed: int) -> int:
    n = len(data)
    h = (seed ^ (n * MUL)) & M64
    nblocks = n // 8
    for i in range(nblocks):
        k = int.from_bytes(data[8 * i:8 * i + 8], "little")
        k = (k * MUL) & M64
        k ^= k >> 47
        k = (k * MUL) & M64
        h ^= k
        h = (h * MUL) & M64
    tail = data[8 * nblocks:]
    rem = n & 7
    if rem:
        for j in range(rem - 1, -1, -1):
            h ^= tail[j] << (8 * j)
        h = (h * MUL) & M64
    h ^= h >> 47
    h = (h * MUL) & M64
    h ^= h >> 47
    return h


def string_hash(s: str) -> int:
    return murmur64a(s.encode("utf-8"), 11)


def mix64(h: int, k: int) -> int:
    k = (k * MUL) & M64
    k ^= k >> 47
    k ^= MUL
    h ^= k
    return (h * MUL) & M64


def mix32(h: int, k: int) -> int:
    k = (k * 0xCC9E2D51) & M32
    k ^= k >> 15
    k = (k * 0x1B873593) & M32
    h ^= k
    h = ((h << 13) | (h >> 19)) & M32
    return (h * 5 + 0xE6546B64) & M32


def nat_hash(n: int) -> int:
    return n & M64


def literal_nat_hash(n: int) -> int:
    words = []
    while n:
        words.append(n & M64)
        n >>= 64
    if not words:
        return 0
    h = words[0]
    for w in words[1:]:
        h = mix64(h, w)
    return h


def name_hash(comps) -> int:
    h = 1723
    for c in comps:
        if isinstance(c, str):
            h = mix64(h, string_hash(c))
        else:
            h = mix64(h, c if c < (1 << 64) else 17)
    return h


def fold7(hs) -> int:
    r = 7
    for x in hs:
        r = mix64(r, x)
    return r


def port_value(kind, inp):
    if kind == "string":
        return string_hash(inp)
    if kind == "name":
        return name_hash(json.loads(inp))
    if kind == "mix64":
        return mix64(inp[0], inp[1])
    if kind == "mix32":
        return mix32(inp[0], inp[1])
    if kind == "nat":
        return nat_hash(int(inp))
    if kind == "literal_nat":
        return literal_nat_hash(int(inp))
    if kind == "int":
        i = int(inp)
        return nat_hash(2 * i) if i >= 0 else nat_hash(2 * (-i - 1) + 1)
    if kind == "bool":
        return 11 if inp else 13
    if kind == "option_nat":
        return 11 if inp is None else mix64(nat_hash(int(inp)), 13)
    if kind == "prod_nat":
        return mix64(nat_hash(int(inp[0])), nat_hash(int(inp[1])))
    if kind in ("list_nat", "array_nat"):
        return fold7(nat_hash(x) for x in inp)
    if kind == "array_name":
        return fold7(name_hash(json.loads(k)) for k in inp)
    return None


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--vectors", required=True)
    ap.add_argument("--second")
    ap.add_argument("--init-constants", required=True)
    ap.add_argument("--texts", required=True)
    ap.add_argument("--report")
    a = ap.parse_args()
    out = []
    ok = True
    names, strings = set(), set()
    counts, checked, mismatches = {}, 0, []
    with open(a.vectors, encoding="utf-8") as fh:
        for line in fh:
            kind, inp, val = line.rstrip("\n").split("\t")
            counts[kind] = counts.get(kind, 0) + 1
            j = json.loads(inp)
            if kind == "name":
                names.add(j)
            elif kind == "string":
                strings.add(j)
            pv = port_value(kind, j)
            if pv is not None:
                checked += 1
                if pv != int(val):
                    mismatches.append(line.rstrip("\n"))
    init = set()
    with open(a.init_constants, encoding="utf-8") as fh:
        next(fh)
        for line in fh:
            init.add(line.split("\t")[1])
    missing = sorted(init - names)
    out.append(f"names\t{'PASS' if not missing else 'FAIL'}\tinit_distinct={len(init)} missing={len(missing)} {missing[:5]}")
    ok &= not missing
    texts = []
    with open(a.texts, encoding="utf-8") as fh:
        texts = [json.loads(l) for l in fh if l.strip()]
    tmiss = [t for t in texts if t not in strings]
    out.append(f"texts\t{'PASS' if not tmiss else 'FAIL'}\ttexts={len(texts)} missing={len(tmiss)}")
    ok &= not tmiss
    if a.second:
        h1 = hashlib.sha256(open(a.vectors, "rb").read()).hexdigest()
        h2 = hashlib.sha256(open(a.second, "rb").read()).hexdigest()
        out.append(f"repeat\t{'PASS' if h1 == h2 else 'FAIL'}\tsha256 {h1} {h2}")
        ok &= h1 == h2
    out.append(f"port\t{'PASS' if not mismatches else 'FAIL'}\tchecked={checked} mismatches={len(mismatches)} {mismatches[:5]}")
    ok &= not mismatches
    out.append("counts\t" + json.dumps(dict(sorted(counts.items()))))
    out.append("G-2: " + ("PASS" if ok else "FAIL"))
    text = "\n".join(out) + "\n"
    sys.stdout.write(text)
    if a.report:
        with open(a.report, "w", encoding="utf-8") as fh:
            fh.write(text)
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
