#!/bin/bash
# run-doors.sh OUT_DIR [extra args]: one guarded run of `grammardump doors` on Lean,Lake, with the
# hand files of this directory (or SEEDS / SITES / REGS when set: the planted gates of the
# regeneration test use them). The environment of ../run.sh applies (OXILEAN_LEAN_SYSROOT,
# OXILEAN_LEAN_GUARD, OXILEAN_LEAN_LIMIT_MB: a run needs about 2.4 GB, give it 6000; the build of the
# tool, `../run.sh build`, about 4.2 GB, give it 7000). Writes OUT_DIR/doors.tsv (the crate's
# data/doors.tsv) and OUT_DIR/doors.report.tsv (the witness paths and counts; not shipped).
# Exit 4: something is left unclassified (an extern, a registry, a site, an attribute).
# REG_SEARCH (default bounded): the registry search; the shipped table is `bounded` (premise
# REG-BOUND); `fixpoint` is a measurement only and does not write the shipped table.
set -u
here="$(cd "$(dirname "$0")" && pwd)"
out="$1"; shift
mkdir -p "$out"
exec "$here/../run.sh" doors --import Lean,Lake \
  --seeds "${SEEDS:-$here/doors.seeds.tsv}" --sites "${SITES:-$here/doors.sites.tsv}" \
  --regs "${REGS:-$here/doors.reg.tsv}" --out "$out/doors.tsv" --report "$out/doors.report.tsv" \
  --reg-search "${REG_SEARCH:-bounded}" "$@"
