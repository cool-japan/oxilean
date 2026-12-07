#!/usr/bin/env python3
"""Per-module constants of Lean's .olean files, read without running Lean (wave E0 step 4a).

Why: the dump of part 1b covers `import Init` only; Std has distinct constant names (part 1h route 2) but no
per-module list.  This reader walks the compacted object graph of a module's files and writes, for every
module below ROOT's `Std` (or any prefix), the constants in `ModuleData.constNames` order with their kind, the
`isUnsafe`/`partial` exclusion of the dump's rule (LD/Basic.lean `exclusion`: `ConstantInfo.isUnsafe`, then
`ConstantInfo.isPartial`, a definition of safety `partial`), and the `first` flag
(first module that has the name in the import order of `import Init Std`).

Ports (Lean 4.37.0-rc1, Apache-2.0), read from the fetched sources:
  src/library/module.cpp  `olean_header` (88 bytes), data size at 88, data from 96, root pointer = first
                          8 bytes of data; a pointer is an absolute address, file offset = address - base
  src/runtime/compact.cpp, src/include/lean/lean.h  object layout (8-byte header: rc i32, cs_sz u16,
                          other u8 = number of object fields, tag u8; array, string, boxed scalars)
  src/Lean/Environment.lean  `ModuleData` (field order), `readModuleDataParts` (parts .olean, .olean.server,
                          .olean.private: the private part holds the complete data and points into the
                          earlier parts), `importModulesCore` (the order of environments)
  src/Lean/Declaration.lean  `ConstantInfo` constructor order and the `*Val` structures (object fields first,
                          then scalar fields in declaration order)

Usage:  olean_reader.py --lib-dir DIR/lib/lean --root Std --root Init --out FILE
        (roots are given in import order; the umbrella modules `Init`, `Std` are read too)
The output is a TSV (module, pos, name, kind, excluded, first), sorted by module name then pos, no time stamp.
"""
import argparse
import json
import os
import struct
import sys

KINDS = ["axiom", "defn", "thm", "opaque", "quot", "induct", "ctor", "rec"]
# (index of the unsafe flag among the scalar bytes) per ConstantInfo tag; None = cannot be unsafe;
# defn stores `safety` (`DefinitionSafety`: unsafe = 0, safe = 1, partial = 2), the others store a Bool
UNSAFE_AT = {0: 0, 1: 0, 2: None, 3: 0, 4: None, 5: 1, 6: 0, 7: 1}
HEADER = 88


class Region:
    def __init__(self, path):
        with open(path, "rb") as fh:
            self.buf = fh.read()
        if self.buf[:5] != b"olean":
            raise ValueError(f"{path}: not an olean file")
        self.base = struct.unpack_from("<Q", self.buf, HEADER - 8)[0]
        self.size = len(self.buf)
        self.root = struct.unpack_from("<Q", self.buf, HEADER + 8)[0]


class Heap:
    def __init__(self, paths):
        self.regions = [Region(p) for p in paths]
        self.cache = {}

    def region(self, addr):
        for r in self.regions:
            if r.base <= addr < r.base + r.size:
                return r
        raise ValueError(f"address {addr:#x} in no region")

    def header(self, addr):
        r = self.region(addr)
        off = addr - r.base
        rc, cs_sz, other, tag = struct.unpack_from("<iHBB", r.buf, off)
        return r, off, cs_sz, other, tag

    def ctor_field(self, addr, i):
        r, off, _, other, tag = self.header(addr)
        return struct.unpack_from("<Q", r.buf, off + 8 + 8 * i)[0]

    def ctor_scalar(self, addr, byte_index):
        r, off, _, other, tag = self.header(addr)
        return r.buf[off + 8 + 8 * other + byte_index]

    def tag(self, addr):
        return self.header(addr)[4]

    def array(self, addr):
        r, off, _, _, tag = self.header(addr)
        if tag != 246:
            raise ValueError("not an array")
        n = struct.unpack_from("<Q", r.buf, off + 8)[0]
        return list(struct.unpack_from(f"<{n}Q", r.buf, off + 24))

    def string(self, addr):
        r, off, _, _, tag = self.header(addr)
        if tag != 249:
            raise ValueError("not a string")
        n = struct.unpack_from("<Q", r.buf, off + 8)[0]
        return r.buf[off + 32:off + 32 + n - 1].decode("utf-8")

    def name(self, addr):
        """Name -> list of components (str or int)."""
        if addr in self.cache:
            return self.cache[addr]
        if addr & 1:
            if addr >> 1 != 0:
                raise ValueError("boxed non-zero name")
            out = []
        else:
            _, _, _, other, tag = self.header(addr)
            pre = self.name(self.ctor_field(addr, 0))
            if tag == 1:
                out = pre + [self.string(self.ctor_field(addr, 1))]
            elif tag == 2:
                v = self.ctor_field(addr, 1)
                if not v & 1:
                    raise ValueError("big numeral in a name")
                out = pre + [v >> 1]
            else:
                raise ValueError(f"name tag {tag}")
        self.cache[addr] = out
        return out


def module_files(lib_dir, parts):
    base = os.path.join(lib_dir, *parts)
    files = [base + ".olean"]
    if os.path.exists(base + ".olean.private"):
        files = [base + ".olean", base + ".olean.server", base + ".olean.private"]
    for f in files:
        if not os.path.exists(f):
            raise FileNotFoundError(f)
    return files


ATTR_EXTENSIONS = ["Lean.externAttr", "Lean.Compiler.implementedByAttr"]


def read_attr_entries(heap, root):
    """(extension, declaration name) of every entry of the ParametricAttribute extensions in ATTR_EXTENSIONS:
    `ModuleData.entries : Array (Name x Array EnvExtensionEntry)`, and a ParametricAttribute entry is a pair
    (declName, data) (Lean/Attributes.lean, `ParametricAttribute`)."""
    out = []
    for pair in heap.array(heap.ctor_field(root, 4)):
        ext = ".".join(str(x) for x in heap.name(heap.ctor_field(pair, 0)))
        if ext not in ATTR_EXTENSIONS:
            continue
        for e in heap.array(heap.ctor_field(pair, 1)):
            data = heap.ctor_field(e, 1)
            # implementedByAttr's data is the implementing declaration's Name; externAttr's is ExternAttrData
            target = heap.name(data) if ext.endswith("implementedByAttr") else None
            out.append((ext, heap.name(heap.ctor_field(e, 0)), target))
    return out


def read_module(lib_dir, parts):
    heap = Heap(module_files(lib_dir, parts))
    root = heap.regions[-1].root
    # ModuleData objects: imports, constNames, constants, extraConstNames, entries, constTrie?, extraConstTrie?;
    # scalar: isModule
    imports = []
    for imp in heap.array(heap.ctor_field(root, 0)):
        imports.append(heap.name(heap.ctor_field(imp, 0)))
    names = [heap.name(a) for a in heap.array(heap.ctor_field(root, 1))]
    infos = heap.array(heap.ctor_field(root, 2))
    if len(names) != len(infos):
        raise ValueError("constNames and constants differ in length")
    out = []
    for nm, ci in zip(names, infos):
        tag = heap.tag(ci)
        val = heap.ctor_field(ci, 0)
        at = UNSAFE_AT[tag]
        excl = ""
        if at is not None:
            b = heap.ctor_scalar(val, at)
            if (b == 0) if tag == 1 else (b != 0):
                excl = "isUnsafe"
            elif tag == 1 and b == 2:
                excl = "partial"
        out.append((nm, KINDS[tag], excl))
    return imports, out, read_attr_entries(heap, root)


def key(parts):
    return json.dumps(parts, ensure_ascii=False, separators=(",", ":"))


def import_order(lib_dir, roots):
    """The module order of `importModules #[roots]` (Lean.Environment `importModulesCore`: depth first,
    imports in header order, a module after its imports)."""
    order, seen, cache = [], set(), {}

    def imports_of(parts):
        k = tuple(parts)
        if k not in cache:
            cache[k] = read_module(lib_dir, parts)
        return cache[k][0]

    def visit(parts):
        k = tuple(parts)
        if k in seen:
            return
        seen.add(k)
        for imp in imports_of(parts):
            visit(imp)
        order.append(list(parts))

    for r in roots:
        visit(r)
    return order, cache


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--lib-dir", required=True)
    ap.add_argument("--root", action="append", required=True, help="root module, in import order")
    ap.add_argument("--only-prefix", action="append", help="write only modules below this top component")
    ap.add_argument("--out", required=True)
    ap.add_argument("--attr-out", help="TSV of the extern / implemented_by entries (module, extension, name, target: the implementing declaration for implemented_by)")
    a = ap.parse_args()
    roots = [r.split(".") for r in a.root]
    order, cache = import_order(a.lib_dir, roots)
    first_module = {}
    for parts in order:
        for nm, _k, _u in cache[tuple(parts)][1]:
            first_module.setdefault(key(nm), tuple(parts))
    rows = []
    for parts in order:
        if a.only_prefix and parts[0] not in a.only_prefix:
            continue
        for pos, (nm, kind, excl) in enumerate(cache[tuple(parts)][1]):
            k = key(nm)
            rows.append((".".join(parts), pos, k, kind, excl,
                         1 if first_module[k] == tuple(parts) else 0))
    rows.sort(key=lambda r: (r[0].encode("utf-8"), r[1]))
    tmp = a.out + ".tmp"
    with open(tmp, "w", encoding="utf-8", newline="\n") as fh:
        fh.write("module\tpos\tname\tkind\texcluded\tfirst\n")
        for r in rows:
            fh.write("\t".join(str(x) for x in r) + "\n")
    os.replace(tmp, a.out)
    if a.attr_out:
        arows = []
        for parts in order:
            if a.only_prefix and parts[0] not in a.only_prefix:
                continue
            for ext, nm, target in cache[tuple(parts)][2]:
                arows.append((".".join(parts), ext, key(nm), "" if target is None else key(target)))
        arows.sort(key=lambda r: (r[0].encode("utf-8"), r[1], r[2]))
        with open(a.attr_out, "w", encoding="utf-8", newline="\n") as fh:
            fh.write("module\textension\tname\ttarget\n")
            for r in arows:
                fh.write("\t".join(r) + "\n")
    with open(a.out + ".order", "w", encoding="utf-8", newline="\n") as fh:
        for parts in order:
            fh.write(key(parts) + "\n")
    print(f"modules={len(order)} rows={len(rows)}")


if __name__ == "__main__":
    sys.exit(main())
