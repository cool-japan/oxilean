#!/usr/bin/env python3
"""not_dumped_extensions.py: the input of the reader survey (extension_readers.py, gatekeeper GK-8 (1)).

Lists every environment extension with entries at the private level (the probe's
`extension-census.private.tsv`) that no table of the dump holds (the dump's `tables.private/TABLES.tsv`,
column `extension`), most entries first (then by name). A private extension's name
(`_private.<module>.0.<name>`) is compared without its private prefix, as `TABLES.tsv` may name it
either way.

usage: not_dumped_extensions.py CENSUS_PRIVATE_TSV TABLES_TSV OUT_TSV
  writes OUT_TSV: extension, modules_with_entries, entries_private
"""
import sys


def user(ext):
    parts = ext.split(".")
    if parts and parts[0] == "_private" and "0" in parts:
        return ".".join(parts[parts.index("0") + 1:])
    return ext


def main():
    if len(sys.argv) != 4:
        sys.stderr.write(__doc__)
        sys.exit(2)
    census, tables, out = sys.argv[1:]
    with open(tables) as f:
        header = f.readline().rstrip("\n").split("\t")
        col = header.index("extension")
        held = {user(line.rstrip("\n").split("\t")[col]) for line in f if line.strip()}
    rows = []
    with open(census) as f:
        header = f.readline().rstrip("\n").split("\t")
        c = {k: i for i, k in enumerate(header)}
        for line in f:
            cells = line.rstrip("\n").split("\t")
            if cells[c["level"]] != "private":
                continue
            ext, mods, n = cells[c["extension"]], int(cells[c["modules_with_entries"]]), int(cells[c["entries"]])
            if n > 0 and user(ext) not in held:
                rows.append((ext, mods, n))
    rows.sort(key=lambda r: (-r[2], r[0]))
    with open(out, "w") as f:
        f.write("extension\tmodules_with_entries\tentries_private\n")
        for ext, mods, n in rows:
            f.write(f"{ext}\t{mods}\t{n}\n")
    print(f"NOT_DUMPED\t{len(rows)} extensions\t{sum(r[2] for r in rows)} entries")


if __name__ == "__main__":
    main()
