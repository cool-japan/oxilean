# oxilean-cli

[![Crates.io](https://img.shields.io/crates/v/oxilean-cli.svg)](https://crates.io/crates/oxilean-cli)
[![Docs.rs](https://docs.rs/oxilean-cli/badge.svg)](https://docs.rs/oxilean-cli)

> **Command-line interface for the OxiLean theorem prover**

The CLI provides the user-facing entry point for checking proofs, running the REPL, and managing OxiLean projects.

71,822 SLOC -- CLI with argument parsing, subcommand dispatch, file checking, interactive REPL and language server (303 source files, 2,244 tests passing).

## Usage

```bash
# Show version (also: oxilean --version, oxilean -V)
oxilean version

# Show help (also: oxilean --help, oxilean -h)
oxilean help

# Check a file
oxilean check file.oxilean

# Start interactive REPL (also the default with no arguments)
oxilean repl

# Start the LSP server on stdio (also: oxilean serve, oxilean --lsp), with the infoview
# side channel for `oxilean-tui --attach`
oxilean lsp [--no-infoview] [--infoview-dir DIR] [--verbose]

# Serve the wasm playground
oxilean playground
```

`--help` / `-h` and `--version` / `-V` are handled by the binary and exit 0. `-v` is intentionally not an alias for version (it means `--verbose`). Any other first argument is treated as a file name and checked, so `oxilean file.oxilean` is the same as `oxilean check file.oxilean`.

## Commands

| Command | Status | Description |
|---------|--------|-------------|
| `check <file>` | Implemented | Type-check an `.oxilean` source file |
| `repl` | Implemented | Interactive proof REPL (default with no arguments) |
| `lsp` / `serve` / `--lsp` | Implemented | Language server on stdio, with the infoview side channel |
| `playground` | Implemented | Static-file server for the wasm playground (pure `std::net`) |
| `version` / `--version` / `-V` | Implemented | Print version information |
| `help` / `--help` / `-h` | Implemented | Print usage information |

Language server options: `--no-infoview` starts it without the side channel, `--infoview-dir DIR` writes the server's discovery record into DIR (default: `$OXILEAN_INFOVIEW_DIR`, else the per-user runtime directory; one record per server, so several editor windows each have theirs), `--verbose` logs the side channel (the endpoint and its kind, the record, the editor's answers to `window/showDocument`) to stderr. The side channel listens on a Unix socket; when it cannot (the socket path is too long, binding fails, a system without Unix sockets) it falls back to TCP on 127.0.0.1, says so on stderr and to the user (`window/showMessage`), and serves a TCP client only after it presented the secret of the server's discovery record (mode 0600); `oxilean-tui --attach` reads it from there. An existing `--infoview-dir` that other users can open is refused (the server never changes its mode). Every side-channel client has a bounded queue, so a client that stops reading cannot make the server grow. A `navigate` of a client is shown in the editor only for a `file:` URI of an open document or of a file inside a workspace folder; any other URI gets an error and no request reaches the editor. Nothing but LSP frames is written to stdout; a side channel that cannot start is reported on stderr and the server runs without it. Editor setup (VS Code extension in `src/lsp/editor/vscode/`, Neovim): see [docs/FAQ.md](../../docs/FAQ.md#ide-integration).

Admitted proofs: `check` and the build step promise verification, so they follow the frontend's one rule (`FileElab::first_blocker`): they fail on the first error and on a declaration whose tactic proof ran to the end but was not checked by the kernel (`Unverified proof: …`; OxiLean's tactics build no proof terms yet), or that uses one; a file whose only admitted proofs are the user's own `sorry` passes, as in Lean. The language server shows Lean's warning "declaration uses `sorry`" and OxiLean's "unverified proof: …" as warnings at the declaration's name and never fails on them; admitted declarations stay visible to the commands after them.

The crate also contains build, bench, doc, format, export, watch and project-init modules, with a `CliCommand` parser and help table for them; these are not yet dispatched by the `oxilean` binary's entry point (`src/main/functions.rs`).

## Architecture

```
CLI Argument Parsing
    |
    +-- "check" <file>
    |       |
    |       +-- Read file
    |       +-- oxilean_elab::frontend::elaborate_source, in the prelude environment,
    |       |   command by command (stopping at the first error):
    |       |     Parse -> Surface AST       (oxilean-parse, Parser::from_source)
    |       |     Elaborate -> Kernel Exprs  (oxilean-elab)
    |       |     Type-check via Kernel      (oxilean-kernel)
    |       +-- Report success / the first error
    |
    +-- "repl"
    |       |
    |       +-- Interactive loop:
    |           +-- Read input
    |           +-- Parse + Elaborate
    |           +-- Display goals / results
    |           +-- Accept tactic commands
    |
    +-- "lsp" | "serve" | "--lsp"
    |       -> LSP server on stdio: one thread owns the session; a reader thread (stdin) and
    |          the infoview side channel feed it events; every open file is elaborated by the
    |          same frontend after each change (a burst of changes once), diagnostics in LSP
    |          units (0-based lines, UTF-16 columns); hover (the type of the term,
    |          binder or name under the cursor, else the tactic's goals), go-to-definition,
    |          references and document highlight from the term information of the info
    |          tree (locals by their binder, constants of the file by name);
    |          `oxilean/plainGoal`,
    |          `oxilean/tacticState`, `oxilean/cursorMoved`; the side channel writes a
    |          discovery record and sends cursor, snapshot and diagnostics to attached
    |          `oxilean-tui --attach` clients, and turns their `navigate` into
    |          `window/showDocument`
    |
    +-- "playground"     -> static-file server for the wasm playground
    |
    +-- "version" | "--version" | "-V"
    |       +-- Print version string
    |
    +-- "help" | "--help" | "-h"
            +-- Print usage information
```

## Dependencies

- `oxilean-kernel` -- core type checking
- `oxilean-parse` -- lexing and parsing
- `oxilean-elab` -- elaboration and tactics

## Building

```bash
# Build the CLI binary
cargo build -p oxilean-cli

# Build in release mode
cargo build -p oxilean-cli --release

# Run directly
cargo run --bin oxilean -- version
```

## Testing

```bash
cargo test -p oxilean-cli
```

## License

Copyright COOLJAPAN OU (Team KitaSan). Apache-2.0 -- See [LICENSE](../../LICENSE) for details.
