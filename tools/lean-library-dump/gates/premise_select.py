#!/usr/bin/env python3
"""Choose the three Init modules of the D14 premise (wave E0 part 1g) by a fixed rule over the
private-level library dump (RECORDS.md) and the sources. Deterministic; prints one line per
choice: role, module, the numbers the rule used.

Candidates: modules of modules.txt with a source file <src>/<path>.lean and at least 20 rows in
tables.private/constant.jsonl.
  early      : the candidate with the smallest environment index among those that import at
               least one module (Init.Prelude, the root, imports nothing).
  instances  : among candidates with >= 10 global `instance` entries and >= 10 `simp` entries
               (any set), the one with the fewest constant rows; ties: smallest index.
  structure  : among candidates with >= 1 `structure` entry whose source has a `deriving`
               clause (a line matching ^\\s*deriving\\b or a `deriving` after a structure/inductive
               declaration on the same line), the one with the fewest constant rows; ties: smallest index.
A module chosen for an earlier role is not chosen again.

Usage: premise_select.py LIBDIR SRCROOT [--json OUT]
"""
import collections
import json
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from lib_names import read_names, name_text, root_files  # noqa: E402


def count_by_module(path, pred=lambda r: True):
    c = collections.Counter()
    with open(path, 'rb') as f:
        for line in f:
            r = json.loads(line)
            if pred(r):
                c[r['module']] += 1
    return c


def main():
    lib, src = sys.argv[1], sys.argv[2]
    out = sys.argv[sys.argv.index('--json') + 1] if '--json' in sys.argv else None
    names = read_names(root_files(lib))
    t = lib + '/tables.private/'
    mods = []
    imports = {}
    with open(t + 'module.jsonl', 'rb') as f:
        for line in f:
            r = json.loads(line)
            mods.append((r['idx'], r['module']))
            imports[r['module']] = len(r['imports'])
    consts = count_by_module(t + 'constant.jsonl')
    inst = count_by_module(t + 'instance.jsonl', lambda r: r.get('scope') == 'global')
    simp = count_by_module(t + 'simp.jsonl')
    struct = count_by_module(t + 'structure.jsonl')
    deriving = re.compile(r'(^\s*deriving\b)|(^\s*(structure|inductive|class)\b.*\bderiving\b)', re.M)
    cands = []
    for idx, m in sorted(mods):
        path = os.path.join(src, *map(str, names[m])) + '.lean'
        if consts[m] >= 20 and os.path.exists(path):
            text = open(path, encoding='utf-8').read()
            cands.append(dict(idx=idx, m=m, name=name_text(names[m]), path=path, consts=consts[m],
                              imports=imports[m], inst=inst[m], simp=simp[m], struct=struct[m],
                              deriving=len(deriving.findall(text)), lines=text.count('\n') + 1))
    chosen = []
    used = set()

    def pick(role, pool, key):
        pool = [c for c in pool if c['m'] not in used]
        if not pool:
            chosen.append(dict(role=role, name=None))
            return
        c = min(pool, key=key)
        used.add(c['m'])
        chosen.append(dict(role=role, **{k: v for k, v in c.items() if k != 'm'}))

    pick('early', [c for c in cands if c['imports'] > 0], lambda c: c['idx'])
    pick('instances_simp', [c for c in cands if c['inst'] >= 10 and c['simp'] >= 10],
         lambda c: (c['consts'], c['idx']))
    pick('structure_deriving', [c for c in cands if c['struct'] >= 1 and c['deriving'] >= 1],
         lambda c: (c['consts'], c['idx']))
    print('candidates\t%d' % len(cands))
    for c in chosen:
        print('\t'.join('%s=%s' % (k, v) for k, v in c.items()))
    if out:
        with open(out, 'w') as f:
            json.dump(dict(candidates=len(cands), chosen=chosen), f, indent=1)


if __name__ == '__main__':
    main()
