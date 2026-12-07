"""Shared readers for the corpus-side scripts of wave E0 step 4 (agent ecp-e0-corpus).

Nothing here knows a location: every path comes from the caller.  Everything is deterministic
(sorted, no time stamps).  Names are written as *name keys*: the compact JSON array of the name's
components (numbers stay numbers), the same text the dump's gate files use (RECORDS.md section 2.4).
"""
import gzip
import json
import os
import re
import sys

sys.setrecursionlimit(100000)


def name_key(parts):
    return json.dumps(parts, ensure_ascii=False, separators=(",", ":"))


def key_parts(key):
    return json.loads(key)


def dotted(parts):
    """Display form only (never parsed back): components joined by dots."""
    return ".".join(str(p) for p in parts)


# ------------------------------------------------------------------ name pools of the dump
class NamePool:
    """The `in` records of one or more ndjson files (export + extra), indices checked to equal the
    array length on read (RECORDS.md section 1, "Reading order")."""

    def __init__(self):
        self.pre = [0]
        self.comp = [None]
        self._memo = {0: []}

    def read(self, path):
        with open(path, "rb") as fh:
            for line in fh:
                if not line.startswith(b'{"in":'):
                    continue
                rec = json.loads(line)
                idx = rec["in"]
                if idx != len(self.pre):
                    raise ValueError(f"{path}: name index {idx} != array length {len(self.pre)}")
                if "str" in rec:
                    self.pre.append(rec["str"]["pre"])
                    self.comp.append(rec["str"]["str"])
                else:
                    self.pre.append(rec["num"]["pre"])
                    self.comp.append(rec["num"]["i"])

    def parts(self, idx):
        memo = self._memo
        if idx in memo:
            return memo[idx]
        chain = []
        i = idx
        while i not in memo:
            chain.append(i)
            i = self.pre[i]
        base = memo[i]
        for j in reversed(chain):
            base = base + [self.comp[j]]
            memo[j] = base
        return memo[idx]

    def key(self, idx):
        return name_key(self.parts(idx))


def jsonl(path):
    with open(path, "rb") as fh:
        for line in fh:
            if line.strip():
                yield json.loads(line)


# ------------------------------------------------------------------ trees (goldparse v3 output)
def tree_path(trees_dir, module_parts):
    return os.path.join(trees_dir, *module_parts) + ".jsonl.gz"


def read_tree(trees_dir, module_parts):
    """(header, [command records]) of one source file, or None if the tree is absent."""
    p = tree_path(trees_dir, module_parts)
    if not os.path.exists(p):
        return None
    header = None
    cmds = []
    with gzip.open(p, "rt", encoding="utf-8") as fh:
        for line in fh:
            r = json.loads(line)
            if r.get("type") == "header":
                header = r
            elif r.get("type") == "cmd":
                cmds.append(r)
    return header, cmds


_STR = re.compile(r'"(?:[^"\\]|\\.)*"')
_KIND = re.compile(r"\(([^\s()\[\]\"]+)")


def strip_strings(tree):
    return _STR.sub('""', tree)


def node_kinds(tree):
    """The set of node kinds of a tree text (string literals removed first, so that parentheses
    inside doc comments are not read as nodes)."""
    return set(_KIND.findall(strip_strings(tree)))


# ------------------------------------------------------------------ S-expression reader
def sexp(text):
    """Parse a tree text into nested lists: ('node', kind, children...) is a list whose first
    element is the kind string; `[` `]` groups are lists with a leading None; atoms are strings."""
    toks = []
    i, n = 0, len(text)
    while i < n:
        c = text[i]
        if c in " \n\t":
            i += 1
        elif c in "()[]":
            toks.append(c)
            i += 1
        elif c == '"':
            j = i + 1
            while j < n and text[j] != '"':
                j += 2 if text[j] == "\\" else 1
            toks.append(("s", text[i:j + 1]))
            i = j + 1
        elif c == "«":
            j = text.index("»", i)
            toks.append(("a", text[i:j + 1]))
            i = j + 1
        else:
            j = i
            while j < n and text[j] not in " \n\t()[]\"":
                j += 1
            toks.append(("a", text[i:j]))
            i = j
    pos = 0

    def parse():
        nonlocal pos
        t = toks[pos]
        if t == "(":
            pos += 1
            kind = toks[pos][1] if isinstance(toks[pos], tuple) else None
            pos += 1
            out = [kind]
            while toks[pos] != ")":
                out.append(parse())
            pos += 1
            return out
        if t == "[":
            pos += 1
            out = [None]
            while toks[pos] != "]":
                out.append(parse())
            pos += 1
            return out
        pos += 1
        return t[1]

    return parse()


def walk(node):
    """All list nodes of a parsed tree, preorder."""
    stack = [node]
    while stack:
        x = stack.pop()
        if isinstance(x, list):
            yield x
            stack.extend(reversed(x[1:]))


def sha256_file(path):
    import hashlib
    h = hashlib.sha256()
    with open(path, "rb") as fh:
        for chunk in iter(lambda: fh.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()
