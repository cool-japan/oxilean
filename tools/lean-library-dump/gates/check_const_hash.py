#!/usr/bin/env python3
"""check_const_hash.py: the structural hash gate of the library dump (gatekeeper GK-2, Python part).

Recomputes, from a lean4export NDJSON file (the dump's `<root>.ndjson` / `<root>.exported.ndjson`), the
per-constant structural hashes that `libraryprobe hash` computes from a fresh Lean environment
(probe/Probe.lean, namespace `LP.H`, copied from the verifier ecp-e0-v-real's `vprobe`; the hash is
defined in RECORDS.md section 10), and compares them constant by constant at three strengths:

  full  binder names, binder infos, mdata data (`reprStr` text), `letE` nondep, literals: what
        `Expr.equal` distinguishes;
  nn    without binder names;
  nnbi  without binder names and binder infos.

A difference is classified by the weakest strength at which it shows: `binder_names_only`,
`binder_info`, or `structure`. The gate passes when every constant of the export is in Lean's
environment with equal full hashes of kind, level parameters, type, value and the other fields, and
the constants of Lean's environment that the export lacks are exactly the excluded list given with
`--excluded` (a named set: every missing name must be in it and every listed name must be missing).

Named cases (`--named`): the binders of a few constants whose binder data a LeanExport (`Expr.eqv`)
pool got wrong, with the binder info and name real Lean prints for them (`#check @HEq.rfl` etc.
under the pinned toolchain, verifier ecp-e0-v-real, lean/binders.lean): each is checked in the
export's own records.

The script derives the verifier's `py/vhash3.py` (ecp-e0-v-real), extended by the named set, the
named cases and a non-zero exit.

usage: check_const_hash.py --export FILE --lean-hash FILE --excluded FILE --out PREFIX [--named]
                          [--base-hash FILE]… [--extra FILE --copies FILE] [--expected-layering JSON --level L]
  --excluded FILE   one canonical name text (JSON array) per line, or a TSV whose first column is one
                    (excluded-unsafe.tsv of the probe, with a header line)
Layered dump (RECORDS.md sections 3 and 10): --lean-hash is the probe's hash of the canonical
environment (the bases' roots, then the root) and --base-hash the base gate's probe hash file of the
same level (repeatable). Every constant of Lean's environment is then exactly one of: an own export
constant with equal hashes (`own`); excluded (`excluded`); a base constant whose line equals the base
gate's line (`base_same`); a base constant whose line differs from the base's and equals the full
hash of one of the dump's own `constant_copy` rows with `envCopy` true (`base_replaced`: the
canonical environment resolves the name to this library's copy). --extra is the level's extra pool
file (the copies' expressions are there or in the export) and --copies the level's
`constant_copy.jsonl`. A constant in none of the classes fails (`residual`). With
--expected-layering (expected_layering.py's file, written from the probe's files before the dump) the
class sizes and the replaced names of --level must equal it.
--hash-rows-out FILE writes the full hash of every export constant (`export`, no module) and, with
--copies, of every `constant_copy` row (`copy`, its module and pos): source, module (name key), pos,
name (name key), kind, then the hex hashes of the level parameters, type, value and the other fields;
the corpus lists (build_gs_lists.py `--copy-hashes`) compare the copies of a name with it.
exit 0 pass, 1 fail, 2 usage
"""
import argparse, collections, json, sys

M = (1 << 64) - 1
P = 0x100000001b3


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
SAF = {"unsafe": 0, "safe": 1, "partial": 2}
QK = {"type": 0, "ctor": 1, "lift": 2, "ind": 3}

# (constant, binder position in its type, binder name, binder info), from real Lean:
#   @HEq.rfl : ∀ {α : Sort u_1} {a : α}, a ≍ a
#   @Classical.ofNonempty : {α : Sort u} → [Nonempty α] → α   (an anonymous instance binder)
#   Ord.toBEq {α : Type u} (ord : Ord α) : BEq α
NAMED = [
    ("HEq.rfl", 1, "a", "implicit"),
    ("Classical.ofNonempty", 1, None, "instImplicit"),
    ("Ord.toBEq", 1, "ord", "default"),
]


def hints(h):
    if h == "opaque":
        return 1
    if h == "abbrev":
        return 2
    return mixs(3, [h["regular"] & M])


def name_key_of_text(text):
    return text


def read_excluded(path):
    out = {}
    with open(path, encoding='utf-8') as f:
        for ln, line in enumerate(f):
            line = line.rstrip("\n")
            if not line:
                continue
            first = line.split("\t")[0]
            if not first.startswith("["):
                if ln == 0:
                    continue  # header
                raise SystemExit(f"bad excluded line {ln + 1}: {line[:120]}")
            # the name's hash (as `hname` of the probe), so that no text rendering is compared
            h = 1
            for c in json.loads(first):
                h = mixs(3, [h, c & M]) if isinstance(c, int) else mixs(2, [h, hstr(c)])
            out[h] = ".".join(str(c) for c in json.loads(first))
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--export", required=True)
    ap.add_argument("--lean-hash", required=True)
    ap.add_argument("--excluded", required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--named", action="store_true")
    ap.add_argument("--base-hash", action="append", default=[])
    ap.add_argument("--extra")
    ap.add_argument("--copies")
    ap.add_argument("--expected-layering")
    ap.add_argument("--level")
    ap.add_argument("--hash-rows-out")
    a = ap.parse_args()
    if (a.extra is None) != (a.copies is None) or (a.expected_layering is not None and a.level is None):
        ap.error("--extra and --copies go together; --expected-layering needs --level")

    names = [1]
    nametext = [""]
    namekey = [()]
    levels = [11]
    e1, e2, e3 = [], [], []
    # for the named cases: the forallE records (name index, binder info, body)
    pis = {}
    consts = {}
    named_types = {}
    named_wanted = {n for (n, _, _, _) in NAMED} if a.named else set()

    def hnames(l):
        return mixs(61, [names[i] for i in l])

    def lps(l):
        return mixs(50, [names[i] for i in l])

    def add(nm, kind, lp, t, v, r1, r2, r3=None):
        if nametext[nm] in named_wanted:
            named_types[nametext[nm]] = t
        consts[names[nm]] = (kind, lp, e1[t], v[0], r1, e2[t], v[1], r2, e3[t], v[2],
                             r3 if r3 is not None else r2, nametext[nm])

    pool_files = [a.export] + ([a.extra] if a.extra else [])
    for path in pool_files:
      with open(path, encoding='utf-8') as f:
        for line in f:
            j = json.loads(line)
            if "in" in j:
                i = j["in"]
                if i != len(names):
                    raise SystemExit(f"name index {i} out of order")
                if "str" in j:
                    p = j["str"]["pre"]; s = j["str"]["str"]
                    names.append(mixs(2, [names[p], hstr(s)]))
                    nametext.append((nametext[p] + "." if nametext[p] else "") + s)
                    namekey.append(namekey[p] + (s,))
                else:
                    p = j["num"]["pre"]; k = j["num"]["i"]
                    names.append(mixs(3, [names[p], k & M]))
                    nametext.append((nametext[p] + "." if nametext[p] else "") + str(k))
                    namekey.append(namekey[p] + (k,))
            elif "il" in j:
                if j["il"] != len(levels):
                    raise SystemExit(f"level index {j['il']} out of order")
                if "succ" in j: levels.append(mixs(12, [levels[j["succ"]]]))
                elif "max" in j: x, y = j["max"]; levels.append(mixs(13, [levels[x], levels[y]]))
                elif "imax" in j: x, y = j["imax"]; levels.append(mixs(14, [levels[x], levels[y]]))
                elif "param" in j: levels.append(mixs(15, [names[j["param"]]]))
                else: raise SystemExit("bad level " + line)
            elif "ie" in j:
                idx = j["ie"]
                if idx != len(e1):
                    raise SystemExit(f"expr index {idx} out of order")
                c3 = None
                if "bvar" in j:
                    x = mixs(21, [j["bvar"] & M]); h1 = h2 = x
                elif "sort" in j:
                    h1 = h2 = mixs(22, [levels[j["sort"]]])
                elif "const" in j:
                    c = j["const"]; h1 = h2 = mixs(23, [names[c["name"]]] + [levels[u] for u in c["us"]])
                elif "app" in j:
                    c = j["app"]
                    h1 = mixs(24, [e1[c["fn"]], e1[c["arg"]]]); h2 = mixs(24, [e2[c["fn"]], e2[c["arg"]]])
                    c3 = mixs(24, [e3[c["fn"]], e3[c["arg"]]])
                elif "lam" in j or "forallE" in j:
                    tag, c = (25, j["lam"]) if "lam" in j else (26, j["forallE"])
                    bi = BI[c["binderInfo"]]
                    h1 = mixs(tag, [names[c["name"]], e1[c["type"]], e1[c["body"]], bi])
                    h2 = mixs(tag, [0, e2[c["type"]], e2[c["body"]], bi])
                    c3 = mixs(tag, [0, e3[c["type"]], e3[c["body"]], 0])
                    if tag == 26 and named_wanted:
                        pis[idx] = (c["name"], c["binderInfo"], c["body"])
                elif "letE" in j:
                    c = j["letE"]; nd = 1 if c["nondep"] else 0
                    h1 = mixs(27, [names[c["name"]], e1[c["type"]], e1[c["value"]], e1[c["body"]], nd])
                    h2 = mixs(27, [0, e2[c["type"]], e2[c["value"]], e2[c["body"]], nd])
                    c3 = mixs(27, [0, e3[c["type"]], e3[c["value"]], e3[c["body"]], nd])
                elif "natVal" in j:
                    h1 = h2 = mixs(28, [hstr(j["natVal"])])
                elif "strVal" in j:
                    h1 = h2 = mixs(29, [hstr(j["strVal"])])
                elif "mdata" in j:
                    c = j["mdata"]
                    k = mixs(40, [mixs(41, [hstr(kk), hstr(vv)]) for kk, vv in c["data"].items()])
                    h1 = mixs(30, [k, e1[c["expr"]]]); h2 = mixs(30, [k, e2[c["expr"]]]); c3 = mixs(30, [k, e3[c["expr"]]])
                elif "proj" in j:
                    c = j["proj"]
                    h1 = mixs(31, [names[c["typeName"]], c["idx"] & M, e1[c["struct"]]])
                    h2 = mixs(31, [names[c["typeName"]], c["idx"] & M, e2[c["struct"]]])
                    c3 = mixs(31, [names[c["typeName"]], c["idx"] & M, e3[c["struct"]]])
                else:
                    raise SystemExit("unknown expression record " + line[:200])
                e1.append(h1); e2.append(h2); e3.append(h2 if c3 is None else c3)
            elif "def" in j:
                d = j["def"]; r = mixs(60, [hints(d["hints"]), SAF[d["safety"]], hnames(d["all"])])
                add(d["name"], "defn", lps(d["levelParams"]), d["type"], (e1[d["value"]], e2[d["value"]], e3[d["value"]]), r, r)
            elif "thm" in j:
                d = j["thm"]; r = mixs(62, [hnames(d["all"])])
                add(d["name"], "thm", lps(d["levelParams"]), d["type"], (e1[d["value"]], e2[d["value"]], e3[d["value"]]), r, r)
            elif "opaque" in j:
                d = j["opaque"]; r = mixs(63, [1 if d["isUnsafe"] else 0, hnames(d["all"])])
                add(d["name"], "opaque", lps(d["levelParams"]), d["type"], (e1[d["value"]], e2[d["value"]], e3[d["value"]]), r, r)
            elif "axiom" in j:
                d = j["axiom"]; r = mixs(64, [1 if d["isUnsafe"] else 0])
                add(d["name"], "axiom", lps(d["levelParams"]), d["type"], (0, 0, 0), r, r)
            elif "quot" in j:
                d = j["quot"]; r = mixs(65, [QK[d["kind"]]])
                add(d["name"], "quot", lps(d["levelParams"]), d["type"], (0, 0, 0), r, r)
            elif "inductive" in j:
                d = j["inductive"]
                for t in d["types"]:
                    r = mixs(66, [t["numParams"], t["numIndices"], hnames(t["all"]), hnames(t["ctors"]), t["numNested"],
                                  1 if t["isRec"] else 0, 1 if t["isUnsafe"] else 0, 1 if t["isReflexive"] else 0])
                    add(t["name"], "induct", lps(t["levelParams"]), t["type"], (0, 0, 0), r, r)
                for c in d["ctors"]:
                    r = mixs(67, [names[c["induct"]], c["cidx"], c["numParams"], c["numFields"], 1 if c["isUnsafe"] else 0])
                    add(c["name"], "ctor", lps(c["levelParams"]), c["type"], (0, 0, 0), r, r)
                for c in d["recs"]:
                    def f(rs, c=c):
                        return mixs(68, [hnames(c["all"]), c["numParams"], c["numIndices"], c["numMotives"], c["numMinors"],
                                         mixs(69, rs), 1 if c["k"] else 0, 1 if c["isUnsafe"] else 0])
                    rs1 = [mixs(70, [names[x["ctor"]], x["nfields"], e1[x["rhs"]]]) for x in c["rules"]]
                    rs2 = [mixs(70, [names[x["ctor"]], x["nfields"], e2[x["rhs"]]]) for x in c["rules"]]
                    rs3 = [mixs(70, [names[x["ctor"]], x["nfields"], e3[x["rhs"]]]) for x in c["rules"]]
                    add(c["name"], "rec", lps(c["levelParams"]), c["type"], (0, 0, 0), f(rs1), f(rs2), f(rs3))
            elif "meta" in j:
                pass
            else:
                raise SystemExit("unknown record " + line[:200])

    def copy_tuple(r):
        """(kind, level parameters, type, value, rest) full hashes of a `constant_copy` row."""
        kind = r["kind"]
        if kind == "defn":
            rest = mixs(60, [hints(r["hints"]), SAF[r["safety"]], hnames(r["all"])])
        elif kind == "thm":
            rest = mixs(62, [hnames(r["all"])])
        elif kind == "opaque":
            rest = mixs(63, [1 if r["isUnsafe"] else 0, hnames(r["all"])])
        elif kind == "axiom":
            rest = mixs(64, [1 if r["isUnsafe"] else 0])
        else:
            raise SystemExit(f"constant_copy row of kind {kind}: no hash rule")
        v = e1[r["value"]] if r.get("value") is not None else 0
        return (kind, lps(r["levelParams"]), e1[r["type"]], v, rest)

    if a.hash_rows_out:
        def nk(i):
            return json.dumps(list(namekey[i]), separators=(",", ":"), ensure_ascii=False)
        name_idx = {names[i]: i for i in range(1, len(names))}
        with open(a.hash_rows_out, "w", encoding="utf-8") as f:
            for h, c in consts.items():
                f.write("export\t\t\t%s\t%s\t%x\t%x\t%x\t%x\n" % (nk(name_idx[h]), c[0], c[1], c[2], c[3], c[4]))
            if a.copies:
                with open(a.copies, encoding="utf-8") as cf:
                    for line in cf:
                        if line.strip():
                            r = json.loads(line)
                            t = copy_tuple(r)
                            f.write("copy\t%s\t%d\t%s\t%s\t%x\t%x\t%x\t%x\n"
                                    % (nk(r["module"]), r["pos"], nk(r["name"]), t[0], t[1], t[2], t[3], t[4]))

    lean = {}
    with open(a.lean_hash, encoding='utf-8') as f:
        for line in f:
            p = line.rstrip("\n").split("\t")
            lean[int(p[0], 16)] = (p[1], int(p[2], 16), int(p[3], 16), int(p[4], 16), int(p[5], 16),
                                   int(p[6], 16), int(p[7], 16), int(p[8], 16), int(p[9], 16), int(p[10], 16),
                                   int(p[11], 16), p[12])
    excluded = read_excluded(a.excluded)
    stats = collections.Counter()
    out = []
    for h, c in consts.items():
        l = lean.get(h)
        if l is None:
            stats["export_not_in_lean"] += 1
            out.append(f"not_in_lean\t{c[11]}")
            continue
        kind, lp, t1, v1, r1, t2, v2, r2, t3, v3, r3, disp = c
        stats["compared"] += 1
        issues = []
        if kind != l[0]:
            issues.append("kind")
        if lp != l[1]:
            issues.append("levelParams")
        for nm, a1, b1, a2, b2, a3, b3 in (("type", t1, l[2], t2, l[5], t3, l[8]),
                                           ("value", v1, l[3], v2, l[6], v3, l[9]),
                                           ("rest", r1, l[4], r2, l[7], r3, l[10])):
            if a1 != b1:
                issues.append(nm + (":binder_names_only" if a2 == b2 else (":binder_info" if a3 == b3 else ":structure")))
        if issues:
            stats["differing"] += 1
            for i in issues:
                stats["diff_" + i] += 1
            out.append(f"diff\t{kind}\t{'+'.join(issues)}\t{l[11]}")
        else:
            stats["equal"] += 1
    missing = {}
    for h, l in lean.items():
        if h not in consts:
            missing[h] = l[11]
    stats["lean_not_in_export"] = len(missing)
    layering_fail = []
    if a.base_hash:
        # layered dump: the four classes (see the usage text)
        base = {}
        for bp in a.base_hash:
            with open(bp, encoding='utf-8') as f:
                for line in f:
                    p = line.rstrip("\n").split("\t")
                    base[int(p[0], 16)] = tuple([p[1]] + [int(x, 16) for x in p[2:12]])
        copy_full = collections.defaultdict(set)
        n_copies = 0
        if a.copies:
            with open(a.copies, encoding='utf-8') as f:
                for line in f:
                    if not line.strip():
                        continue
                    r = json.loads(line)
                    if not r["envCopy"]:
                        continue
                    n_copies += 1
                    copy_full[names[r["name"]]].add(copy_tuple(r))
        cls = collections.Counter()
        cls["own"] = stats["compared"]
        replaced = []
        rest_missing = {}
        for h, n in missing.items():
            l = lean[h]
            if h in excluded:
                cls["excluded"] += 1
            elif h in base and base[h] == l[:11]:
                cls["base_same"] += 1
            elif h in base and l[:5] in copy_full.get(h, set()):
                cls["base_replaced"] += 1
                replaced.append(n)
            else:
                rest_missing[h] = n
        cls["residual"] = len(rest_missing)
        for k in ("own", "excluded", "base_same", "base_replaced", "residual"):
            stats["class_" + k] = cls[k]
        stats["envcopy_rows_hashed"] = n_copies
        for n in sorted(replaced):
            out.append(f"base_replaced\t{n}")
        print("LAYERING\t" + "\t".join(f"{k}={cls[k]}" for k in ("own", "excluded", "base_same", "base_replaced", "residual"))
              + f"\treplaced={sorted(replaced)}")
        if a.expected_layering:
            exp = json.load(open(a.expected_layering, encoding='utf-8'))[a.level]
            for k in ("own", "excluded", "base_same", "base_replaced"):
                if exp[k] != cls[k]:
                    layering_fail.append(f"{k} {cls[k]} expected {exp[k]}")
            if sorted(x["name"] for x in exp["replaced"]) != sorted(replaced):
                layering_fail.append(f"replaced {sorted(replaced)} expected {[x['name'] for x in exp['replaced']]}")
            if exp["constants"] != len(lean):
                layering_fail.append(f"constants {len(lean)} expected {exp['constants']}")
            print("LAYERING expected " + ("equal" if not layering_fail else "DIFFERS: " + "; ".join(layering_fail)))
            for x in layering_fail:
                out.append(f"layering_expected\t{x}")
        unexplained = sorted(rest_missing.values())
    else:
        unexplained = sorted(missing[h] for h in missing if h not in excluded)
    excluded_present = sorted(excluded[h] for h in excluded if h not in missing)
    stats["lean_not_in_export_unexplained"] = len(unexplained)
    stats["excluded_but_exported_or_absent"] = len(excluded_present)
    for n in unexplained:
        out.append(f"lean_not_in_export_unexplained\t{n}")
    for n in excluded_present:
        out.append(f"excluded_not_missing\t{n}")
    named_fail = 0
    if a.named:
        for (cn, pos, bname, binfo) in NAMED:
            t = named_types.get(cn)
            if t is None:
                out.append(f"named_absent\t{cn}"); named_fail += 1; continue
            cur, ok, got = t, False, None
            for _ in range(pos):
                if cur not in pis:
                    break
                cur = pis[cur][2]
            if cur in pis:
                ni, bi, _ = pis[cur]
                got = (nametext[ni], bi)
                ok = bi == binfo and (bname is None or nametext[ni] == bname)
            print(f"NAMED\t{cn}\tbinder {pos}\texpected {bname or '*'} {binfo}\tgot {got}\t{'ok' if ok else 'FAIL'}")
            if not ok:
                named_fail += 1
                out.append(f"named_fail\t{cn}\t{got}")
        stats["named_failures"] = named_fail
    with open(a.out + ".diffs.tsv", "w", encoding='utf-8') as fo:
        fo.write("\n".join(sorted(out)) + ("\n" if out else ""))
    with open(a.out + ".stats.tsv", "w", encoding='utf-8') as fo:
        for k, v in sorted(stats.items()):
            fo.write(f"{k}\t{v}\n")
    for k, v in sorted(stats.items()):
        print(f"{k}\t{v}")
    for line in sorted(out)[:20]:
        print("  " + line)
    ok = (stats["differing"] == 0 and stats["export_not_in_lean"] == 0 and not unexplained
          and not excluded_present and named_fail == 0 and stats["compared"] > 0 and not layering_fail)
    print("CONST-HASH " + ("PASS" if ok else "FAIL"))
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
