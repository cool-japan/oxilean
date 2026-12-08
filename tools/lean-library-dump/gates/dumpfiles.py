#!/usr/bin/env python3
"""The file names of a library dump directory (RECORDS.md section 1): the root module is read from
`root-module.txt` (written by the private run), never assumed. Imported by the gates; run alone it
prints the root module's name text of DUMP_DIR.

usage: dumpfiles.py DUMP_DIR
"""
import json
import os
import sys


def root_key(dump):
    """The root module's name key (component list) of a dump directory."""
    path = os.path.join(dump, "root-module.txt")
    with open(path, encoding="utf-8") as fh:
        line = fh.readline().strip()
    comps = json.loads(line)
    if not isinstance(comps, list) or not comps:
        raise ValueError(f"{path}: not a name key: {line}")
    return comps


def root_text(dump):
    """The root module's name text (`Init`, `Std`): the base of the dump's file names."""
    return ".".join(str(c) for c in root_key(dump))


def export_file(dump, level):
    """The export of a level (the server level's declarations are the exported level's)."""
    base = root_text(dump)
    return os.path.join(dump, {"private": f"{base}.ndjson", "exported": f"{base}.exported.ndjson",
                               "server": f"{base}.exported.ndjson"}[level])


def extra_file(dump, level):
    """The extra pool file of a level (continuing the numbering of `export_file`)."""
    base = root_text(dump)
    return os.path.join(dump, {"private": f"{base}.extra.ndjson", "exported": f"{base}.exported.extra.ndjson",
                               "server": f"{base}.server.extra.ndjson"}[level])


def export_rel(dump, level):
    """`export_file` relative to the dump directory."""
    return os.path.relpath(export_file(dump, level), dump)


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.stderr.write(__doc__)
        sys.exit(64)
    print(root_text(sys.argv[1]))
