#!/usr/bin/env python3
"""Inputs of `librarydump hash-vectors` (wave E0 part 1c, gate G-2) from `librarydump file` outputs.

Usage: hash_inputs.py OUTDIR TEXTS NAME_ARRAYS STEM...
TEXTS gets one JSON string per command that is not `eoi` (the trimmed command text that
`elabCommandTopLevel` hashes, field `quotText`); NAME_ARRAYS gets one JSON array of `nameKey`
texts per declaration command with `declId`s (the array `MutualDef.lean:1575` hashes).
Prints the counts."""
import json
import os
import sys


def main():
    out, texts_path, arrays_path, stems = sys.argv[1], sys.argv[2], sys.argv[3], sys.argv[4:]
    texts, arrays = [], []
    for stem in stems:
        with open(os.path.join(out, stem + ".commands.jsonl"), encoding="utf-8") as fh:
            for line in fh:
                r = json.loads(line)
                if r["rec"] != "command" or json.loads(r["kind"]) == ["Lean", "Parser", "Command", "eoi"]:
                    continue
                texts.append(r["quotText"])
                ids = [d["name"] for d in r["quotHintIndices"]["declIds"]]
                if ids:
                    arrays.append(ids)
    with open(texts_path, "w", encoding="utf-8") as fh:
        for t in texts:
            fh.write(json.dumps(t, ensure_ascii=False) + "\n")
    with open(arrays_path, "w", encoding="utf-8") as fh:
        for a in arrays:
            fh.write(json.dumps(a, ensure_ascii=False) + "\n")
    print(f"texts={len(texts)} distinct_texts={len(set(texts))} name_arrays={len(arrays)}")


if __name__ == "__main__":
    main()
