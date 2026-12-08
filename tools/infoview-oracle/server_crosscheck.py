#!/usr/bin/env python3
"""Cross-check of the records' cursor intervals against the real Lean language server.

Usage:
    server_crosscheck.py [--dir DIR] [--show N] NAME.lean [NAME.lean ...]

For each fixture (one server process per fixture), it starts the pinned Lean's `lean --server` (the
`bin/lean` under `$OXILEAN_LEAN_BIN --print-prefix`) in an empty temporary directory, opens the file,
waits until its diagnostics are complete
(`textDocument/waitForDiagnostics`), and sends `$/lean/plainGoal` at every character start of the file
(position as 0-based line / UTF-16 column; the line feed of a CRLF pair is no cursor position and is
skipped). The recorder predicts the same answer from
`<name>.steps.jsonl`: at a byte position, the steps whose `cursor_before` / `cursor_after` interval holds
it, each contributing its `goals_before` / `goals_after` `pretty` strings; no such step means no answer
(null). Goal lists are compared in order: where several steps are selected (the runs of a tactic under
`all_goals`, `any_goals`, `<;>`, `repeat`), the server concatenates their goals in the order of
`goalsAt?`, which is the order of the info tree; the prediction lists the steps by id (pre-order of the
tree, the order of the records) and each step's goals in their own order.

Environment: OXILEAN_LEAN_BIN is required (no default): the pinned Lean or a guarded wrapper, asked only
for `--print-prefix`. OXILEAN_LEAN_GUARD, when set, is the command that runs ONE Lean process under the
memory watchdog and the machine-wide Lean lock, called as `$OXILEAN_LEAN_GUARD 4000 <command> [args...]`
(the convention of tools/lean-grammar-dump/run.sh; on the shared machine `leanlock.sh`). A guard of that
kind starts its command in the background, where a non-interactive shell gives it /dev/null as stdin,
so the server's stdin is passed through a named pipe: the guarded command is
`bash -c 'exec "$1" --server < "$2"' lean-server <lean> <fifo>`. Without OXILEAN_LEAN_GUARD the server is
started directly with a pipe as stdin. DIR defaults to crates/oxilean-elab/tests/fixtures/steps of
this repository. Exit codes: 0 every position agrees; 1 a difference (the first N are shown); 2 usage,
environment or protocol failure; the memory guard's 75 / 137 are passed through.
"""
import argparse
import bisect
import errno
import fcntl
import json
import os
import subprocess
import sys
import tempfile
import threading
import time
import queue


class GuardExit(Exception):
    """The guard ended before the server read its input (no room, lock not free, or a crash)."""

    def __init__(self, code, err):
        super().__init__(f"guard exit {code}: {err.strip()[:400]}")
        self.code = code

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.normpath(os.path.join(HERE, "..", ".."))
DEFAULT_DIR = os.path.join(REPO, "crates", "oxilean-elab", "tests", "fixtures", "steps")


class Server:
    def __init__(self, lean, guard, cwd):
        if guard:
            fifo = os.path.join(cwd, "stdin.fifo")
            os.mkfifo(fifo)
            cmd = [guard, "4000", "/bin/bash", "-c", 'exec "$1" --server < "$2"', "lean-server", lean, fifo]
            self.p = subprocess.Popen(cmd, cwd=cwd, stdin=subprocess.DEVNULL,
                                      stdout=subprocess.PIPE, stderr=subprocess.PIPE)
            fd = None
            while fd is None:
                try:
                    fd = os.open(fifo, os.O_WRONLY | os.O_NONBLOCK)
                except OSError as e:
                    if e.errno != errno.ENXIO:
                        raise
                    if self.p.poll() is not None:
                        err = self.p.stderr.read().decode("utf-8", "replace")
                        raise GuardExit(self.p.returncode, err)
                    time.sleep(0.2)
            flags = fcntl.fcntl(fd, fcntl.F_GETFL)
            fcntl.fcntl(fd, fcntl.F_SETFL, flags & ~os.O_NONBLOCK)
            self.stdin = os.fdopen(fd, "wb")
        else:
            self.p = subprocess.Popen([lean, "--server"], cwd=cwd, stdin=subprocess.PIPE,
                                      stdout=subprocess.PIPE, stderr=subprocess.PIPE)
            self.stdin = self.p.stdin
        self.next_id = 1
        self.inbox = queue.Queue()
        self.reader = threading.Thread(target=self._read, daemon=True)
        self.reader.start()

    def _read(self):
        out = self.p.stdout
        while True:
            headers = {}
            while True:
                line = out.readline()
                if not line:
                    self.inbox.put(None)
                    return
                line = line.decode("ascii", "replace").strip()
                if not line:
                    break
                k, _, v = line.partition(":")
                headers[k.strip().lower()] = v.strip()
            n = int(headers.get("content-length", "0"))
            body = out.read(n)
            self.inbox.put(json.loads(body.decode("utf-8")))

    def send(self, msg):
        data = json.dumps(msg, ensure_ascii=False).encode("utf-8")
        self.stdin.write(b"Content-Length: %d\r\n\r\n" % len(data) + data)
        self.stdin.flush()

    def notify(self, method, params):
        self.send({"jsonrpc": "2.0", "method": method, "params": params})

    def request(self, method, params, timeout=600):
        rid = self.next_id
        self.next_id += 1
        self.send({"jsonrpc": "2.0", "id": rid, "method": method, "params": params})
        while True:
            msg = self.inbox.get(timeout=timeout)
            if msg is None:
                raise RuntimeError(f"server closed the connection while waiting for {method}")
            if "method" in msg and "id" in msg:
                # a request from the server (registerCapability and the like): answer with null
                self.send({"jsonrpc": "2.0", "id": msg["id"], "result": None})
                continue
            if msg.get("id") == rid:
                if "error" in msg:
                    raise RuntimeError(f"{method}: {msg['error']}")
                return msg.get("result")

    def close(self):
        try:
            self.request("shutdown", None, timeout=60)
            self.notify("exit", None)
        except (RuntimeError, queue.Empty, BrokenPipeError, OSError):
            pass
        try:
            self.stdin.close()
        except OSError:
            pass
        try:
            self.p.wait(timeout=60)
        except subprocess.TimeoutExpired:
            self.p.kill()
            self.p.wait(timeout=60)
        return self.p.returncode


def char_starts(data):
    return [i for i, b in enumerate(data) if b & 0xC0 != 0x80] + [len(data)]


def cursor_positions(data, starts):
    """The character starts a cursor can be at: every one but the line feed of a CRLF pair (CR LF is
    one line terminator; an editor puts no cursor between them, and Lean's server, which works on
    the CRLF-normalized text, reads that column as the start of the next line)."""
    return [b for b in starts if not (0 < b < len(data) and data[b] == 0x0A and data[b - 1] == 0x0D)]


def lsp_pos(data, line_starts, b):
    line = bisect.bisect_right(line_starts, b) - 1
    seg = data[line_starts[line]:b].decode("utf-8")
    return line, len(seg.encode("utf-16-le")) // 2


def predictions(records, starts):
    """byte position -> list of goal pretty strings in step-id order (absent: no step selected there)."""
    pred = {}
    for line in open(records, encoding="utf-8"):
        r = json.loads(line)
        if r["rec"] != "step":
            continue
        for key, goals in (("cursor_before", r["goals_before"]), ("cursor_after", r["goals_after"])):
            for x, y in r[key]:
                lo = bisect.bisect_left(starts, x)
                for c in starts[lo:]:
                    if c >= y and not (x == y == c):
                        break
                    pred.setdefault(c, []).extend(g["pretty"] for g in goals)
                    if x == y:
                        break
    return pred


def check_one(lean, guard, d, name, show):
    path = os.path.abspath(os.path.join(d, name))
    data = open(path, "rb").read()
    text = data.decode("utf-8")
    starts = char_starts(data)
    positions = cursor_positions(data, starts)
    line_starts = [0] + [i + 1 for i, b in enumerate(data) if b == 0x0A]
    pred = predictions(os.path.join(d, name[:-5] + ".steps.jsonl"), starts)
    uri = "file://" + path
    with tempfile.TemporaryDirectory(prefix="infoview-oracle-server.") as cwd:
        srv = Server(lean, guard, cwd)
        try:
            srv.request("initialize", {"processId": os.getpid(), "rootUri": None, "capabilities": {}})
            srv.notify("initialized", {})
            srv.notify("textDocument/didOpen", {"textDocument": {
                "uri": uri, "languageId": "lean4", "version": 1, "text": text}})
            srv.request("textDocument/waitForDiagnostics", {"uri": uri, "version": 1})
            agree = 0
            diffs = []
            for b in positions:
                line, col = lsp_pos(data, line_starts, b)
                res = srv.request("$/lean/plainGoal", {"textDocument": {"uri": uri},
                                                       "position": {"line": line, "character": col}})
                got = None if res is None else list(res.get("goals", []))
                want = None if b not in pred else list(pred[b])
                if got == want:
                    agree += 1
                else:
                    diffs.append((b, line, col, got, want))
        finally:
            rc = srv.close()
    if rc in (75, 137):
        print(f"{name}: memory guard exit {rc}")
        sys.exit(rc)
    print(f"{name}: {len(positions)} positions, {agree} agree, {len(diffs)} differ")
    for b, line, col, got, want in diffs[:show]:
        ctx = data[max(0, b - 12):b].decode("utf-8", "replace") + "‸" + data[b:b + 12].decode("utf-8", "replace")
        print(f"  byte {b} ({line + 1}:{col}) {ctx!r}\n    server : {got}\n    records: {want}")
    return len(diffs)


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--dir", default=DEFAULT_DIR)
    ap.add_argument("--show", type=int, default=8)
    ap.add_argument("names", nargs="+")
    args = ap.parse_args()
    lean = os.environ.get("OXILEAN_LEAN_BIN")
    if not lean:
        print("server_crosscheck.py: OXILEAN_LEAN_BIN is not set. Refusing.", file=sys.stderr)
        return 2
    guard = os.environ.get("OXILEAN_LEAN_GUARD") or None
    prefix = subprocess.run([lean, "--print-prefix"], capture_output=True)
    if prefix.returncode != 0:
        print(f"server_crosscheck.py: '{lean} --print-prefix' failed (exit {prefix.returncode})", file=sys.stderr)
        return prefix.returncode if prefix.returncode in (75, 137) else 2
    real = os.path.join(prefix.stdout.decode("utf-8").strip(), "bin", "lean")
    total = 0
    for name in args.names:
        try:
            total += check_one(real, guard, args.dir, name, args.show)
        except GuardExit as e:
            print(f"{name}: {e}", file=sys.stderr)
            return e.code if e.code in (75, 137) else 2
        except (RuntimeError, queue.Empty, OSError, ValueError) as e:
            print(f"{name}: protocol failure: {e}", file=sys.stderr)
            return 2
    return 1 if total else 0


if __name__ == "__main__":
    sys.exit(main())
