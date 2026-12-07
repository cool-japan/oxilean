"""Shared reader: the name pool of a library dump (`in` records of lean4export format 3.1.0, plus
the continuation in the `.extra.ndjson` file; RECORDS.md section 2.1), and name keys."""
import json


def read_names(paths):
    names = [()]  # index 0: anonymous, as a tuple of components
    for p in paths:
        with open(p, 'rb') as f:
            for line in f:
                if not line.startswith(b'{"in"'):
                    continue
                r = json.loads(line)
                i = r['in']
                if i != len(names):
                    raise ValueError('name index %d out of order in %s' % (i, p))
                if 'str' in r:
                    names.append(names[r['str']['pre']] + (r['str']['str'],))
                else:
                    names.append(names[r['num']['pre']] + (r['num']['i'],))
    return names


def name_text(comps):
    """Dotted text (no escaping); for display and file lookups only."""
    return '.'.join(str(c) for c in comps)


def name_key(comps):
    return json.dumps(list(comps), ensure_ascii=False, separators=(',', ':'))


def root_files(library):
    """The private-level export and its pool continuation of a dump directory, named by the dump's
    root module (`root-module.txt`, the name key the dump writes; RECORDS.md section 1)."""
    import os
    with open(os.path.join(library, 'root-module.txt'), encoding='utf-8') as f:
        root = name_text(json.loads(f.read()))
    return [os.path.join(library, root + '.ndjson'), os.path.join(library, root + '.extra.ndjson')]
