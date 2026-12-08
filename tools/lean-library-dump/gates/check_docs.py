#!/usr/bin/env python3
"""check_docs.py: the docstring of every constant, assembled from the dumped tables, against Lean's
`findDocString?` (gatekeeper GK-8 (2); the reference is `libraryprobe docs`, probe/LP/Docs.lean).

The assembly is a port of Lean 4.37's lookup, step by step:

* `findDocString?` (`Lean/DocString.lean:35-44`): the tactic alternative's canonical name
  (`alternativeOfTactic`, `Lean/Parser/Tactic/Doc.lean:48-54`, the `tactic_alternative` rows of the
  name's module), then the simple docstring of that name followed by the tactic extensions
  (`getTacticExtensionString`, `Doc.lean:259-271`, the `tactic_doc_ext` rows of every module in
  module order) and the recommended spellings (`getRecommendedSpellingString`,
  `Lean/Parser/Term/Doc.lean:72-85`, the `recommended_spelling_by_name` rows of every module in
  module order), then `rewriteManualLinks` (`Lean/DocString/Links.lean:108-180`) with the manual root;
* `findSimpleDocString?` / `findInternalDocString?` (`Lean/DocString/Markdown.lean:654-665`,
  `Lean/DocString/Extension.lean:203-217`): `inherit_doc` of the name's module (followed), else
  `doc_string`, else `verso_doc_string` (its Markdown as the dump wrote it), else the builtin
  docstrings of the Lean binary when `includeBuiltin` (no table: a constant whose text comes only
  from them is named and counted, not compared);
* `MapDeclarationExtension.find?` (`Lean/EnvExtension.lean:306-313`): a name's entry is looked up
  among the entries of the module that holds the constant (`getModuleIdxFor?`).

Also printed: the baseline the gatekeeper measured, the `doc_string` table alone against Lean's text.

usage: check_docs.py DUMP_DIR VALUES_DIR LEVEL [--manual-root URL] [--report FILE] [--base DUMP_DIR]…
  LEVEL  private | server (the levels whose tables hold the docstrings)
  --base a base dump (repeatable, lowest library first): DUMP_DIR is a layered dump (RECORDS.md
         section 3) and VALUES_DIR the probe of the canonical environment; every constant of that
         environment is compared, and the assembly reads the bases' tables and the dump's together
         (modules in environment order, identified by name: `find?` looks in the module that holds
         the name, the tactic extensions and spellings span every module)
  --manual-root  the root `rewriteManualLinks` uses (default: LEAN_MANUAL_ROOT, as run.sh fixes it);
                 checked against the root the probe printed in VALUES_DIR/../probe-logs/docs-LEVEL.out
                 when that file exists
exit 0 pass, 1 fail, 2 usage
"""
import collections
import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import dumpfiles  # noqa: E402


def read_names(dump, level):
    comps = [()]
    for path in (dumpfiles.export_file(dump, level), dumpfiles.extra_file(dump, level)):
        with open(path, encoding="utf-8") as f:
            for line in f:
                if not line.startswith('{"in"'):
                    continue
                j = json.loads(line)
                if j["in"] != len(comps):
                    raise SystemExit(f"{path}: name index out of order")
                if "str" in j:
                    comps.append(comps[j["str"]["pre"]] + (j["str"]["str"],))
                else:
                    comps.append(comps[j["num"]["pre"]] + (j["num"]["i"],))
    return comps


def rows(tdir, table):
    path = os.path.join(tdir, f"{table}.jsonl")
    with open(path, encoding="utf-8") as f:
        for line in f:
            yield json.loads(line)


# --- Lean's character classes (ASCII, `Init/Data/Char/Basic.lean`) -----------------------------
def is_alphanum(c):
    return ("a" <= c <= "z") or ("A" <= c <= "Z") or ("0" <= c <= "9")


def is_whitespace(c):
    return c in (" ", "\t", "\r", "\n")


def trim_ascii_end(s):
    i = len(s)
    while i > 0 and is_whitespace(s[i - 1]):
        i -= 1
    return s[:i]


# --- rewriteManualLinks (`Lean/DocString/Links.lean`) --------------------------------------------
DOMAINS = {"section": "Verso.Genre.Manual.section", "errorExplanation": "Manual.errorExplanation"}


def url_char(c):
    return (is_alphanum(c) or c in "-._~" or c in ":/?#[]@" or c in "!$&'*+,;=")


def manual_rw(path):
    parts = path.split("/")
    if parts == [""]:
        return None, "Missing documentation type"
    kind, args = parts[0], parts[1:]
    if kind in DOMAINS:
        if len(args) == 1:
            if args[0] == "":
                return None, f"Empty {kind} ID"
            return f"find/?domain={DOMAINS[kind]}&name={args[0]}", None
        return None, f"Expected one item after `{kind}`, but got {lean_list(args)}"
    acceptable = ", ".join(f"`{k}`" for k in DOMAINS)
    return None, f"Unknown documentation type `{kind}`. Expected one of the following: {acceptable}"


def lean_list(xs):
    return "[" + ", ".join(xs) + "]"


def rewrite_manual_links(s, root):
    """`rewriteManualLinksCore` then the error report of `rewriteManualLinks`."""
    scheme = "lean-manual://"
    out = []
    errors = []
    i, n = 0, len(s)
    while i < n:
        c = s[i]
        pre = i
        i += 1
        if not s.startswith(scheme, pre):
            out.append(c)
            continue
        start = pre + len(scheme)
        j = start
        while j < n:
            c2 = s[j]
            pre2 = j
            j += 1
            if url_char(c2) and j < n:
                continue
            path, err = manual_rw(s[start:pre2])
            if err is not None:
                errors.append((pre, pre2, err))
                out.append(c)
                break
            out.append(root + path)
            out.append(c2)
            i = j
            break
    res = "".join(out)
    if errors:
        report = ("**❌ Syntax Errors in Lean Language Reference Links**\n\n"
                  "The `lean-manual` URL scheme is used to link to the version of the Lean reference manual that\n"
                  "corresponds to this version of Lean. Errors occurred while processing the links in this documentation\n"
                  "comment:\n")
        report += "".join(f" * ```{s[a:b]}```: {m}\n\n" for a, b, m in errors)
        return res + "\n\n" + report
    return res


# --- the extension strings -------------------------------------------------------------------------
def tactic_extension_string(exts):
    if not exts:
        return ""

    def indent_line(line):
        return (line if all(is_whitespace(ch) for ch in line) else "   " + line) + "\n"

    def bullet(st):
        lines = st.split("\n")
        if len(lines) == 1:
            return " * " + lines[0] + "\n\n"
        return " * " + lines[0] + "\n" + "".join(indent_line(l) for l in lines[1:]) + "\n\n"
    return trim_ascii_end("\n\nExtensions:\n\n" + "".join(bullet(e) for e in exts))


def spelling_string(spellings):
    if not spellings:
        return ""

    def indent_line(line):
        return (line if all(is_whitespace(ch) for ch in line) else "   " + line) + "\n"

    def bullet(sp):
        first = (f" * The recommended spelling of `{sp['notation']}` in identifiers is "
                 f"`{sp['recommendedSpelling']}`")
        info = sp.get("additionalInformation")
        if info is None:
            return first + ".\n\n"
        ls = info.split("\n")
        if len(ls) == 1:
            return first + f" ({trim_ascii_end(ls[0])}).\n\n"
        return first + ".\n\n" + "".join(indent_line(l) for l in ls) + "\n\n"
    return trim_ascii_end("\n\nConventions for notations in identifiers:\n\n" + "".join(bullet(s) for s in spellings))


def main() -> int:
    args = sys.argv[1:]
    report_path = None
    root = os.environ.get("LEAN_MANUAL_ROOT", "https://lean-lang.org/doc/reference/latest/")
    if "--report" in args:
        i = args.index("--report"); report_path = args[i + 1]; del args[i:i + 2]
    if "--manual-root" in args:
        i = args.index("--manual-root"); root = args[i + 1]; del args[i:i + 2]
    bases = []
    while "--base" in args:
        i = args.index("--base"); bases.append(args[i + 1]); del args[i:i + 2]
    if len(args) != 3 or args[2] not in ("private", "server"):
        print(__doc__, file=sys.stderr)
        return 2
    dump, vdir, level = args
    if not root.endswith("/"):
        root += "/"
    out = []

    def say(s):
        out.append(s)
        print(s, flush=True)

    ok = True
    log = os.path.join(os.path.dirname(os.path.abspath(vdir)), "probe-logs", f"docs-{level}.out")
    if os.path.exists(log):
        with open(log, encoding="utf-8") as f:
            text = f.read()
        probe_root = next((p.split("=", 1)[1] for p in text.split() if p.startswith("manual_root=")), None)
        if probe_root is not None and probe_root != root:
            say(f"FAIL manual root: the probe used {probe_root}, this script {root}")
            ok = False
    # every layer (the bases, lowest first, then the dump), modules identified by name: a record's
    # module and names are resolved in its own layer's pools
    mod_order = {}
    holders = collections.defaultdict(list)
    doc = collections.defaultdict(dict)
    inherit = collections.defaultdict(dict)
    verso = collections.defaultdict(dict)
    alt = collections.defaultdict(dict)
    docext = collections.defaultdict(dict)
    spell = collections.defaultdict(dict)
    for layer in bases + [dump]:
        comps = read_names(layer, level)
        tdir = os.path.join(layer, f"tables.{level}")
        for r in rows(tdir, "module"):
            mod_order[comps[r["module"]]] = r["idx"]
        # the modules holding each constant, in module order (the first is the holder)
        for r in rows(tdir, "constant"):
            holders[comps[r["name"]]].append(comps[r["module"]])
        for r in rows(tdir, "doc_string"):
            doc[comps[r["module"]]][comps[r["name"]]] = r["doc"]
        for r in rows(tdir, "inherit_doc"):
            inherit[comps[r["module"]]][comps[r["name"]]] = comps[r["target"]]
        for r in rows(tdir, "verso_doc_string"):
            verso[comps[r["module"]]][comps[r["name"]]] = r["markdown"]
        for r in rows(tdir, "tactic_alternative"):
            alt[comps[r["module"]]][comps[r["tactic"]]] = comps[r["canonical"]]
        for r in rows(tdir, "tactic_doc_ext"):
            docext[comps[r["module"]]][comps[r["tactic"]]] = r["extensions"]
        for r in rows(tdir, "recommended_spelling_by_name"):
            spell[comps[r["module"]]][comps[r["name"]]] = r["spellings"]
    for k in holders:
        holders[k].sort(key=lambda m: mod_order[m])
    # every module's entries, in module order (`importedEntries`)
    mods_sorted = sorted(mod_order, key=lambda m: mod_order[m])

    ambiguous = collections.Counter()

    def find(table, n):
        """`MapDeclarationExtension.find?`: the entry of `n` in the module holding `n`."""
        hs = holders.get(n, [])
        if not hs:
            return None
        hit = table.get(hs[0], {}).get(n)
        if hit is None and any(n in table.get(h, {}) for h in hs[1:]):
            ambiguous[n] += 1
        return hit

    def internal(n, depth=0):
        t = find(inherit, n)
        if t is not None and depth < 64:
            return internal(t, depth + 1)
        d = find(doc, n)
        if d is not None:
            return d
        return find(verso, n)

    def assemble(n):
        canon = find(alt, n)
        name = canon if canon is not None else n
        exts = []
        for m in mods_sorted:
            e = docext[m].get(name)
            if e is not None:
                exts += e
        sps = []
        for m in mods_sorted:
            s = spell[m].get(name)
            if s is not None:
                sps += s
        simple = internal(name)
        if simple is None:
            return None
        return rewrite_manual_links(simple + tactic_extension_string(exts) + spelling_string(sps), root)

    compared = 0
    differing = []
    base_presence, base_text = 0, 0
    builtin_only = []
    with open(os.path.join(vdir, f"docs.{level}.jsonl"), encoding="utf-8") as f:
        for line in f:
            j = json.loads(line)
            n = tuple(j["name"])
            want, want_b = j["doc"], j["docBuiltin"]
            got = assemble(n)
            compared += 1
            if got != want:
                differing.append((n, want, got))
            if want_b != want:
                builtin_only.append(n)
            # baseline: `doc_string` alone
            b = find(doc, n)
            if (b is None) != (want is None):
                base_presence += 1
            elif b is not None and b != want:
                base_text += 1
    say(f"DOCS {level}: {compared} constants compared (includeBuiltin := false), {len(differing)} differing")
    say(f"  baseline (the `doc_string` table alone): {base_presence} names whose presence differs, "
        f"{base_text} texts differ")
    say(f"  includeBuiltin := true differs from false for {len(builtin_only)} constants "
        f"(the builtin docstrings of the Lean binary; no table): {[ '.'.join(map(str, n)) for n in builtin_only[:10]]}")
    say(f"  names held by several modules whose entry is not in the first holder: {len(ambiguous)}")
    for n, want, got in differing[:10]:
        say(f"  e.g. {'.'.join(map(str, n))}: Lean {json.dumps(want)[:200]} assembled {json.dumps(got)[:200]}")
    ok &= not differing
    say(f"DOCS {'PASS' if ok else 'FAIL'} {level}")
    if report_path:
        with open(report_path, "w", encoding="utf-8") as f:
            f.write("\n".join(out) + "\n")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
