# Development setup

## Toolchain

strix pins Rust **1.97.1** in `rust-toolchain.toml` (and `.mise.toml`). With
`mise` or `rustup` the right toolchain installs on demand:

```bash
mise install        # or: rustup will auto-install from rust-toolchain.toml
```

`.cargo/config.toml` turns on the MSRV-aware resolver so cargo prefers
dependency versions compatible with the pinned toolchain.

The docs site builds with Python **3.13**, pinned in `.python-version` (which
`uv` reads) and `.mise.toml`.

## Common tasks

`make help` lists everything. The essentials:

| Command           | Description                                  |
|-------------------|----------------------------------------------|
| `make build`      | Debug build                                  |
| `make run`        | Run against the current directory            |
| `make check`      | `fmt --check` + `clippy -D warnings` + tests |
| `make test`       | Run the test suite                           |
| `make dump`       | Render one frame to stdout as text           |
| `make docs-serve` | Serve the docs locally (needs `uv`)          |

## Inspecting the UI

The TUI takes over the screen, so the fastest feedback loop in tests and headless
runs is `--dump-frame`:

```bash
cargo run -- --dump-frame --width 120 --height 40
```

It builds the app against the current repo, renders one frame to an in-memory
backend, and prints the cell grid as text.

## Logs

`STRIX_LOG=debug strix` raises verbosity; output goes to the log file
(`~/Library/Logs/strix/strix.log` on macOS), never to the terminal.

## CI

`.github/workflows/ci.yml` runs fmt, clippy, tests, and a release build on
every pull request into `main` and on every push to `main`. The pull-request
run is the required gate: strix has outside users, so nothing lands on `main`
without going through a PR and a green CI run — see the branch policy in
`CLAUDE.md`. `.github/workflows/docs.yml` builds the docs site and deploys it
to GitHub Pages when a push to `main` touches `docs/`, and
`.github/workflows/docs-pr.yml` runs the same strict build on pull requests.

## Contributing

Work on a feature/milestone branch, open a pull request against `main`, and
let CI's `ci-success` check gate the merge. There's no direct-push workflow.
