#!/usr/bin/env python3
"""Gate G-3 (positions) of wave E0: check goldparse's positions sidecar against the source bytes.

For every record of `<rel>.pos.jsonl` (written by gold-tools-v3 `goldparse --positions`, format in
its `_POSITIONS.txt`) and the tree text of the matching record of `<rel>.jsonl`:

1. alignment: the canonical bracket text (`tree` / `header_tree`, printed by goldparse's `canonGo`)
   is walked under the guidance of `shape`; every item must be where the shape says, the walk must
   consume the whole text, and `info` must have one entry per item;
2. leaves: for every atom and identifier with `SourceInfo.original`, its text as printed from the
   Syntax object (the atom's value, the identifier's raw text) must equal the source bytes
   `[pos, endPos)`; the leading and trailing spans must lie inside the source and touch the token
   (`leadingStop <= pos`, `trailingStart == endPos`).

3. tiling (gatekeeper GK-21): over all records of a file, the spans `[leadingStart, trailingStop)`
   of the original leaves, in source order, tile the file: each starts where the previous one
   stopped, the first at 0, the last at the end of the file. A leaf whose whole span equals an
   earlier one's is the same token under several alternatives of a `choice` node (Lean's parser
   keeps every alternative) and is counted once (`shared_leaves`). A gap or an overlap is a failure
   unless it is a named expectation (`--expect-gap REL:START-END:REASON`, or the lines of
   `--expect-gaps FILE` in the same form): a known place where Lean's own tree holds no leaf
   (the reason quotes the message real Lean gives there). An expectation that does not occur
   is a failure too.

The source is read as bytes; line endings are not normalized (a CRLF file would show as a
mismatch, which is a finding, not a pass).

Usage:
  check_positions.py --src SRCROOT --out OUTROOT [--report FILE] [--expect-gaps FILE] REL.lean ...
  check_positions.py --src SRCROOT --out OUTROOT --list FILE
Exit 0: every file passed; 1: a failure (listed); 2: usage / missing files.
"""
import argparse
import gzip
import os
import json
import sys


class Misaligned(Exception):
    pass


def unescape_atom(text, i):
    """text[i] == '"'; returns (value, next index)."""
    assert text[i] == '"'
    out = []
    j = i + 1
    while True:
        if j >= len(text):
            raise Misaligned("unterminated atom")
        c = text[j]
        if c == '\\':
            if j + 1 >= len(text) or text[j + 1] not in '\\"':
                raise Misaligned("bad escape in atom")
            out.append(text[j + 1])
            j += 2
        elif c == '"':
            return ''.join(out), j + 1
        else:
            out.append(c)
            j += 1


def read_name_text(text, i):
    """An identifier or kind text: up to a space, ')' or ']' outside «»."""
    j = i
    depth = 0
    while j < len(text):
        c = text[j]
        if c == '«':
            depth += 1
        elif c == '»':
            depth = max(0, depth - 1)
        elif depth == 0 and c in ' )]':
            break
        j += 1
    if j == i:
        raise Misaligned("empty name text at %d" % i)
    return text[i:j], j


def walk(text, shape):
    """Yields (kind, leaf_text_or_None) per item; checks the alignment."""
    items = []
    stack = []  # [opening char, child count]
    i = 0
    for ch in shape:
        if ch in ')]':
            if not stack:
                raise Misaligned("close without open")
            op, _ = stack.pop()
            want = ')' if op == '(' else ']'
            if ch != want or i >= len(text) or text[i] != want:
                raise Misaligned("expected %r at %d" % (want, i))
            i += 1
            if stack:
                stack[-1][1] += 1
            continue
        if stack:
            op, n = stack[-1]
            if op == '(' or n > 0:
                if i >= len(text) or text[i] != ' ':
                    raise Misaligned("expected separator at %d" % i)
                i += 1
        if ch == '(':
            if text[i] != '(':
                raise Misaligned("expected node at %d" % i)
            _, i = read_name_text(text, i + 1)
            items.append(('node', None))
            stack.append(['(', 0])
            continue
        if ch == '[':
            if text[i] != '[':
                raise Misaligned("expected null node at %d" % i)
            i += 1
            items.append(('null', None))
            stack.append(['[', 0])
            continue
        if ch == 'a':
            if text[i] != '"':
                raise Misaligned("expected atom at %d" % i)
            v, i = unescape_atom(text, i)
            items.append(('atom', v))
        elif ch == 'i':
            v, i = read_name_text(text, i)
            items.append(('ident', v))
        elif ch == 'e':
            if text.startswith('[anonymous]', i):
                v, i = '[anonymous]', i + len('[anonymous]')
            else:
                v, i = read_name_text(text, i)
            items.append(('ident_empty_raw', v))
        elif ch == 'm':
            if not text.startswith('<missing>', i):
                raise Misaligned("expected <missing> at %d" % i)
            i += len('<missing>')
            items.append(('missing', None))
        elif ch in 'BY':
            word = '(BODY ' if ch == 'B' else '(BY '
            if not text.startswith(word, i):
                raise Misaligned("expected elision at %d" % i)
            j = text.index(')', i)
            i = j + 1
            items.append(('elided', None))
        else:
            raise Misaligned("unknown shape char %r" % ch)
        if stack:
            stack[-1][1] += 1
    if stack or i != len(text):
        raise Misaligned("walk ended at %d of %d (open %d)" % (i, len(text), len(stack)))
    return items


def check_record(src, tree, pos_rec, stats, fails, where, spans=None):
    shape = pos_rec['shape']
    info = pos_rec['info']
    try:
        items = walk(tree, shape)
    except Misaligned as e:
        fails.append("%s: misaligned: %s" % (where, e))
        stats['misaligned'] += 1
        return
    if len(items) != len(info):
        fails.append("%s: %d items, %d info entries" % (where, len(items), len(info)))
        stats['misaligned'] += 1
        return
    n = len(src)
    for (kind, text), inf in zip(items, info):
        stats['items'] += 1
        tag = inf[0] if isinstance(inf, list) and inf else None
        if tag == 's':
            stats['synthetic'] += 1
        elif inf is None:
            stats['none'] += 1
        if kind not in ('atom', 'ident', 'ident_empty_raw'):
            if tag == 'o':
                stats['original_nonleaf'] += 1
            continue
        stats['leaves'] += 1
        if tag != 'o':
            continue
        stats['original_leaves'] += 1
        _, ls, le, p, ts, te, e = inf
        if not (0 <= ls <= le <= p <= e <= n and ts == e and ts <= te <= n):
            fails.append("%s: bad span %r (source %d bytes)" % (where, inf, n))
            stats['leaf_mismatch'] += 1
            continue
        if spans is not None:
            spans.append((ls, te, (ls, le, p, ts, te, e), where))
        want = b'' if kind == 'ident_empty_raw' else text.encode('utf-8')
        got = src[p:e]
        if got != want:
            fails.append("%s: leaf %s %r != source[%d:%d] %r" % (where, kind, want[:60], p, e, got[:60]))
            stats['leaf_mismatch'] += 1


def open_text(path):
    """The file, or its gzip-compressed form `<path>.gz` (the trees of part 1h)."""
    if not os.path.exists(path) and os.path.exists(path + '.gz'):
        return gzip.open(path + '.gz', 'rt', encoding='utf-8')
    return open(path, encoding='utf-8')


def check_tiling(rel, n, spans, expected, stats, fails, gaps_out, drop=None):
    """Check that the leaf spans tile [0, n); `expected` maps (start, end) -> reason."""
    uniq = {}
    for ls, te, key, where in spans:
        if key in uniq:
            stats['shared_leaves'] += 1
        else:
            uniq[key] = (ls, te, where)
    spans = sorted(uniq.values())
    if drop is not None and spans:
        # planted fault: one original leaf left out of the tree
        del spans[min(drop, len(spans) - 1)]
    found = []
    at = 0
    for ls, te, where in spans:
        if ls != at:
            found.append((at, ls, where))
        at = max(at, te)
    if at != n:
        found.append((at, n, "end of file"))
    seen = set()
    for a, b, where in found:
        reason = expected.get((a, b))
        if reason is not None:
            seen.add((a, b))
            stats['named_gaps'] += 1
            gaps_out.append("%s\t%d-%d\tnamed\t%s" % (rel, a, b, reason))
        else:
            stats['tiling_gaps'] += 1
            kind = "gap" if b > a else "overlap"
            fails.append("%s: tiling %s [%d, %d) before %s" % (rel, kind, a, b, where))
            gaps_out.append("%s\t%d-%d\tunexplained\t%s" % (rel, a, b, where))
    for (a, b), reason in sorted(expected.items()):
        if (a, b) not in seen:
            stats['tiling_gaps'] += 1
            fails.append("%s: named gap [%d, %d) (%s) does not occur" % (rel, a, b, reason))


def check_file(srcroot, outroot, rel, stats, fails, expected=None, gaps_out=None, drop=None):
    base = rel[:-5] if rel.endswith('.lean') else rel
    try:
        src = open('%s/%s' % (srcroot, rel), 'rb').read()
        main = [json.loads(l) for l in open_text('%s/%s.jsonl' % (outroot, base))]
        side = [json.loads(l) for l in open_text('%s/%s.pos.jsonl' % (outroot, base))]
    except OSError as e:
        fails.append("%s: missing file: %s" % (rel, e))
        stats['missing_files'] += 1
        return
    spans = []
    if len(main) != len(side):
        fails.append("%s: %d records, %d sidecar records" % (rel, len(main), len(side)))
        stats['misaligned'] += 1
        return
    for k, (m, s) in enumerate(zip(main, side)):
        if k == 0:
            if s.get('type') != 'header' or m.get('type') != 'header':
                fails.append("%s: first record is not the header" % rel)
                continue
            check_record(src, m['header_tree'], s, stats, fails, "%s:header" % rel, spans)
        else:
            if s.get('type') != 'cmd' or s.get('i') != m.get('i'):
                fails.append("%s: record %d: index mismatch" % (rel, k))
                stats['misaligned'] += 1
                continue
            check_record(src, m['tree'], s, stats, fails, "%s:cmd%d" % (rel, m['i']), spans)
        stats['records'] += 1
    check_tiling(rel, len(src), spans, expected or {}, stats, fails,
                 gaps_out if gaps_out is not None else [], drop)
    stats['files'] += 1


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--src', required=True)
    ap.add_argument('--out', required=True)
    ap.add_argument('--list')
    ap.add_argument('--report')
    ap.add_argument('--expect-gap', action='append', default=[])
    ap.add_argument('--expect-gaps')
    ap.add_argument('--gaps', help='write every gap found (named or not) to this TSV')
    ap.add_argument('--plant-drop-leaf', type=int,
                    help='planted fault: leave out the N-th original leaf of each file from the tiling')
    ap.add_argument('files', nargs='*')
    a = ap.parse_args()
    files = list(a.files)
    if a.list:
        files += [l.strip() for l in open(a.list) if l.strip()]
    if not files:
        print("no files", file=sys.stderr)
        return 2
    stats = {k: 0 for k in ('files', 'records', 'items', 'leaves', 'original_leaves', 'synthetic',
                            'none', 'original_nonleaf', 'leaf_mismatch', 'misaligned', 'missing_files',
                            'named_gaps', 'tiling_gaps', 'shared_leaves')}
    expect_lines = list(a.expect_gap)
    if a.expect_gaps:
        expect_lines += [l.rstrip('\n') for l in open(a.expect_gaps, encoding='utf-8')
                         if l.strip() and not l.startswith('#')]
    expected = {}
    for e in expect_lines:
        rel, rng, reason = e.split(':', 2)
        lo, hi = rng.split('-')
        expected.setdefault(rel, {})[(int(lo), int(hi))] = reason
    fails = []
    gaps_out = []
    for rel in files:
        check_file(a.src, a.out, rel, stats, fails, expected.get(rel, {}), gaps_out,
                   a.plant_drop_leaf)
    if a.gaps:
        open(a.gaps, 'w', encoding='utf-8').write("file\tbytes\tstatus\treason\n"
                                                  + "".join(g + "\n" for g in gaps_out))
    ok = not fails
    lines = ["G-3 positions: %s" % ("PASS" if ok else "FAIL")]
    lines += ["%s\t%d" % (k, v) for k, v in stats.items()]
    lines += ["FAIL\t" + f for f in fails[:200]]
    if len(fails) > 200:
        lines.append("... %d more failures" % (len(fails) - 200))
    text = "\n".join(lines) + "\n"
    sys.stdout.write(text)
    if a.report:
        open(a.report, 'w').write(text)
    return 0 if ok else 1


if __name__ == '__main__':
    sys.exit(main())
