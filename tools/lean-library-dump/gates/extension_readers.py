#!/usr/bin/env python3
"""Gatekeeper GK-8 (1): the reader survey of the extensions the dump does not write.

For every extension of `not-dumped-extensions.tsv` (written by `not_dumped_extensions.py` from the
probe's census: extensions with entries in the library that no table holds), list the files of Lean's own source
(`src/lean`) that mention the extension's declaration outside the file that defines it, and a
decision: `dumped` (a table holds it now: RECORDS.md 4.3), or `not needed` with the rule that
applies. The rules are the gatekeeper's list, applied by name and by the defining file; an
extension needed by elaboration that no table holds yet is `dump (not yet dumped)` with the
reason naming its readers (a decision recorded for the next wave, listed in `NEEDED`); an
extension no rule covers is `UNDECIDED` and the script exits 1.

Readers: files that mention the extension's declaration, and files that call an accessor of it
(a `def` of the defining file whose body mentions the extension, e.g. `getFunIndInfoForInduct?`
for `funIndInfoExt`), outside the defining file.

Usage: extension_readers.py NOT_DUMPED_TSV SRC_LEAN OUT_TSV
(NOT_DUMPED_TSV from not_dumped_extensions.py: the probe's census against the dump's TABLES.tsv)
"""
import os
import re
import sys

# tables added for GK-8 (2) (LD/Tables.lean `extraTables`), by extension name
DUMPED = {
    "Lean.ppUsingAnonymousConstructorAttr": "pp_using_anonymous_constructor",
    "Lean.ppNoDotAttr": "pp_nodot",
    "_private.Lean.Compiler.MetaAttr.0.Lean.metaExt": "meta",
    "Lean.identifierSuggestForAttr.incorrectToExisting": "identifier_suggest_incorrect_to_existing",
    "Lean.identifierSuggestForAttr.existingToIncorrect": "identifier_suggest_existing_to_incorrect",
    "Lean.Elab.deprecatedArgExt": "deprecated_arg",
    "Lean.Elab.deprecatedSyntaxExt": "deprecated_syntax",
    "Lean.Elab.deprecatedSyntaxReplacementExt": "deprecated_syntax_replacement",
    "Lean.deprecatedModuleExt": "deprecated_module",
    "_private.Lean.Util.CollectAxioms.0.Lean.exportedAxiomsExt": "exported_axioms",
    "Lean.attributeExtension": "attribute",
    "Lean.Meta.completionBlackListExt": "completion_black_list",
    "Lean.versoDocStringExt": "verso_doc_string",
    "Lean.Parser.Term.Doc.recommendedSpellingByNameExt": "recommended_spelling_by_name",
    "Lean.Parser.Term.Doc.recommendedSpellingExt": "recommended_spelling",
    "Lean.noncomputableExt": "noncomputable",
    "Lean.externAttr": "extern",
    "Lean.Compiler.implementedByAttr": "implemented_by",
    "Lean.Parser.Tactic.Doc.tacticAlternativeExt": "tactic_alternative",
    "Lean.Parser.Tactic.Doc.tacticNameExt": "tactic_name",
}

# needed by an elaboration feature, not dumped yet (decided 2026-12-06 from the accessor readers)
NEEDED = {
    "Lean.Meta.congrKindsExt": "simp (Meta/Tactic/Simp/Types.lean via mkHCongrWithArityForConst?)",
    "Lean.Meta.funIndInfoExt": "fun_induction / fun_cases (Elab/Tactic/Induction.lean via getFunIndInfoForInduct?)",
    "Lean.Meta.Monotonicity.monotoneExt": "the `monotonicity` tactic that partial_fixpoint's proofs run (findMonoThms, in its own file)",
    "_private.Lean.Meta.MethodSpecs.0.Lean.methodSpecsAttr": "simp's method-spec simprocs (Simp/BuiltinSimprocs/MethodSpecs.lean via getMethodSpecTheorems)",
}

# (rule text, predicate over (extension name, defining file))
RULES = [
    ("derived from dumped entries (ScopedEnvExtension moduleSummary, Lean/ScopedEnvExtension.lean:387-428)",
     lambda n, f: n.endswith(".moduleSummary")),
    ("owned by oxilean-syntax's grammar data (parserExtension)",
     lambda n, f: n == "Lean.Parser.parserExtension"),
    ("Grind (D15)", lambda n, f: ".Grind." in n or "Grind" in (f or "")),
    ("BVDecide (D15)", lambda n, f: "BVDecide" in n),
    ("cbv (D15)", lambda n, f: n.startswith("cbv") or "/Cbv" in (f or "")),
    ("mvcgen (D15)", lambda n, f: "Tactic.Do." in n or "/Do/" in (f or "")),
    # `vcgen`, the experimental drop-in replacement of `mvcgen` on `Meta.Sym` (both D15)
    ("mvcgen's vcgen on Sym (D15)", lambda n, f: "Tactic.VCGen." in n or "/VCGen/" in (f or "")),
    ("compiler or IR (D15)",
     lambda n, f: any(k in n for k in (".Compiler.", ".IR.", "LCNF", "exportAttr", "neverExtractAttr",
                                       "regularInitAttr", "internalSpecMap", "declMetaExt",
                                       "modPkgExt", "ComputedFields"))
     or (f or "").startswith("Lean/Compiler/")),
    ("read only for the current module (module-use bookkeeping, deferred doc checks)",
     lambda n, f: any(k in n for k in ("extraModUses", "indirectModUseExt", "deferredCheckExt",
                                       "versoModuleDocExt"))),
]


DEF_RE = re.compile(r"^(?:@\[[^\]]*\]\s*)?(?:public\s+|private\s+|protected\s+|partial\s+|noncomputable\s+)*def\s+([\w.?!']+)", re.M)
DEFINED_ELSEWHERE = {}


def short(ext):
    base = ext[:-len(".moduleSummary")] if ext.endswith(".moduleSummary") else ext
    return base.split(".")[-1]


def main():
    tsv, src, out = sys.argv[1:4]
    with open(tsv, encoding="utf-8") as f:
        rows = [l.rstrip("\n").split("\t") for l in f][1:]
    files = []
    for root, _, names in os.walk(src):
        for n in names:
            if n.endswith(".lean"):
                p = os.path.join(root, n)
                files.append((os.path.relpath(p, src), open(p, encoding="utf-8", errors="replace").read()))
    files.sort()
    global DEFINED_ELSEWHERE
    DEFINED_ELSEWHERE = {}
    for p, t in files:
        for m in DEF_RE.finditer(t):
            DEFINED_ELSEWHERE.setdefault(m.group(1).split(".")[-1], set()).add(p)
    lines = ["extension\tentries_private\tdefined_in\treaders\tdecision\treason"]
    undecided = 0
    for r in rows:
        ext = r[0]
        s = short(ext)
        defre = re.compile(r"^(?:builtin_)?initialize\s+(?:\w+\s*:\s*)?%s\b|^(?:private\s+|public\s+)*(?:def|abbrev|opaque)\s+%s\b|\b%s\s*:\s*\w*(?:Extension|Attribute)" % (re.escape(s), re.escape(s), re.escape(s)), re.M)
        defined = [p for p, t in files if defre.search(t)]
        if not defined:
            # an extension registered from a descriptor whose `name` is the extension's
            # (`registerSimpleScopedEnvExtension { name := `specMap, … }`)
            descr = re.compile(r"\bname\s*:=\s*`%s\b" % re.escape(s))
            defined = [p for p, t in files if descr.search(t)]
        d = defined[0] if defined else ""
        word = re.compile(r"\b%s\b" % re.escape(s))
        # accessors: defs of the defining file whose text up to the next def mentions the extension
        # (to a fixpoint inside that file: an accessor of an accessor counts), keeping only names
        # no other file defines (a generic name like `getParam` would match every attribute file)
        accessors = set()
        dtext = dict(files).get(d, "")
        defs = []
        for m in DEF_RE.finditer(dtext):
            nxt = DEF_RE.search(dtext, m.end())
            defs.append((m.group(1).split(".")[-1], dtext[m.end(): nxt.start() if nxt else len(dtext)]))
        pats = [word]
        changed = True
        while changed:
            changed = False
            for name, body in defs:
                if name not in accessors and any(p.search(body) for p in pats) \
                        and DEFINED_ELSEWHERE.get(name, set()) <= {d}:
                    accessors.add(name)
                    pats.append(re.compile(r"(?<![\w.])%s(?![\w?!'])" % re.escape(name)))
                    changed = True
        acc_re = [re.compile(r"(?<![\w.])%s(?![\w?!'])" % re.escape(a)) for a in sorted(accessors)]
        readers = [p for p, t in files if p != d and (word.search(t) or any(a.search(t) for a in acc_re))]
        if ext in DUMPED:
            dec, why = "dumped", "table " + DUMPED[ext]
        elif ext in NEEDED:
            dec, why = "dump (not yet dumped)", "needed by " + NEEDED[ext]
        else:
            dec, why = "UNDECIDED", ""
            for text, pred in RULES:
                if pred(ext, d):
                    dec, why = "not needed", text
                    break
        if dec == "UNDECIDED":
            undecided += 1
        lines.append("\t".join([ext, r[2] if len(r) > 2 else "", d, ",".join(readers), dec, why]))
    with open(out, "w", encoding="utf-8") as f:
        f.write("\n".join(lines) + "\n")
    print("extension readers: %d extensions, %d dumped, %d to dump (needed, not yet dumped), %d not needed, %d undecided"
          % (len(rows), sum(1 for l in lines[1:] if "\tdumped\t" in l),
             sum(1 for l in lines[1:] if "\tdump (not yet dumped)\t" in l),
             sum(1 for l in lines[1:] if "\tnot needed\t" in l), undecided))
    for l in lines[1:]:
        if "\tdump (not yet dumped)\t" in l:
            c = l.split("\t")
            print("  TO DUMP %s: %d readers (%s)" % (c[0], len([x for x in c[3].split(",") if x]), c[5]))
    for l in lines[1:]:
        if "\tUNDECIDED\t" in l:
            c = l.split("\t")
            print("  UNDECIDED %s (defined in %s; %d readers)" % (c[0], c[2] or "?", len([x for x in c[3].split(",") if x])))
    return 1 if undecided else 0


if __name__ == "__main__":
    sys.exit(main())
