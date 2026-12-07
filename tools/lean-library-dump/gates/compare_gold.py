#!/usr/bin/env python3
"""Compare two goldparse outputs (<rel>.jsonl) byte for byte after removing the one field that
differs between any two runs of the same binary: `stats.seconds` of the header record (the study
fixtures' MANIFEST.tsv states the same rule). Every other byte must be equal.

Usage: compare_gold.py A.jsonl B.jsonl    exit 0 equal, 1 different, 2 missing
"""
import json
import sys


def norm(path):
    lines = open(path, 'rb').read().split(b'\n')
    hdr = json.loads(lines[0])
    hdr.get('stats', {}).pop('seconds', None)
    # the header is rewritten in Lean's Json.compress form: sorted keys, no spaces
    lines[0] = json.dumps(hdr, sort_keys=True, separators=(',', ':'), ensure_ascii=False).encode('utf-8')
    return lines


def main():
    try:
        a, b = norm(sys.argv[1]), norm(sys.argv[2])
    except OSError as e:
        print("MISSING", e)
        return 2
    if a == b:
        print("SAME")
        return 0
    for k, (x, y) in enumerate(zip(a, b)):
        if x != y:
            print("DIFF line %d" % (k + 1))
            break
    else:
        print("DIFF length %d vs %d" % (len(a), len(b)))
    return 1


if __name__ == '__main__':
    sys.exit(main())
