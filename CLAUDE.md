# strix — Project Conventions

## Direction (read first)

strix is a focused, polished terminal UI for the two git operations done most
often: **staging changes** and **viewing diffs**, plus a toggleable **history
view** (`i`) with a rail-graph commit log. It is becoming the review surface
for agent-written code: **branch review** (`strix diff <base>`) is in scope as
part of "reviewing a changeset," alongside the working tree. It is *not* a
full git client — no commit creation, branch management, merge-conflict
resolution, stashing, or remote operations (see
[Non-goals](docs/reference/architecture.md#non-goals) for the explicit list).
Upcoming on this track: inline comments on a reviewed diff (issue #6) and an
agent-facing skill (issue #7).

**North star.** Visual quality matching a modern editor's diff view (Zed/Cursor),
with first-class mouse *and* keyboard support, fast enough to feel instant on
mid-size repos. When a choice is ambiguous, optimize for *polish and the review
experience* over feature breadth.

## Branch policy

`main` is the primary branch. strix has outside users, so **nothing is
committed to `main` directly**. Work proceeds on feature/milestone branches
(`milestone/<n>-<slug>`), reviewed with `/simplify` during development, and
lands via a pull request. CI (`.github/workflows/ci.yml`, which runs on every
`pull_request` into `main`) is the required merge gate. Docs deploy to GitHub
Pages on pushes to `main` that touch `docs/`.

## Architecture

A single binary crate, split into a library (`src/lib.rs`) and a thin binary
(`src/main.rs`) so all logic is testable from `tests/*_test.rs` and from the
`--dump-frame` path without a real terminal.

- `app.rs` — the `App` struct holds all state (repo, file lists, selection,
  focus, diff mode, theme). The event loop reads an input event, calls
  `App::on_key` / `App::on_mouse`, then redraws from the updated state. State is
  the single source of truth; rendering is a pure function of it.
- `terminal.rs` — terminal setup/teardown (raw mode, alternate screen, mouse
  capture), the event loop, a panic hook that restores the terminal, and
  `dump_frame` (renders one frame to text via ratatui's `TestBackend`).
- `ui/` — rendering only, never mutates state. `mod.rs` lays out header / body /
  footer; `staging.rs` and `diff_view.rs` render the two panes; `theme.rs` is the
  colour palette every widget reads from (no hard-coded colours elsewhere).
- `git/` — repository access (see below), including `git/review.rs`: range
  resolution (`resolve_range`, via gix `merge_base`) and file listing for a
  branch review (paired `git diff-tree` name-status/numstat runs); per-file
  diffs within a range are computed lazily, only for the selected file.
- `config.rs` — config read (`toml`) and write-back (`toml_edit`): explicit
  in-app changes (theme cycle, diff-mode toggle, line-numbers toggle) persist
  to `config.toml` atomically, preserving comments/unknown keys, and never
  overwrite a file that fails to parse.
- `keys.rs` — the configurable keymap (`Action`, defaults, `[keys]` overrides);
  key dispatch itself lives in `App::on_key`/`App::on_mouse` (`app.rs`).
- `comments.rs` — review-comment model, JSON store I/O (`<common_dir>/strix/
  comments.json`, shared across linked worktrees), and the pure re-anchor
  engine; `comments_cli.rs` is the agent-facing `strix comment
  list|add|rm|clear|gc` surface over the same store.

## Git integration

- **Object reads** (blob contents for diffs, refs, discovery) use **gix**
  (gitoxide) — pure-Rust, no subprocess on the diff hot path. This is the spec's
  primary choice and keeps per-file diff reads in-process.
- **Status** is read via `git status --porcelain=v2 --branch -z` and parsed in
  `git/status.rs`. gix *can* compute status, but its iterator API (threads +
  intricate change enums) is far less ergonomic than the stable porcelain
  format; the CLI read runs once per refresh, not on the hot path. This is the
  spec-sanctioned CLI fallback, applied where gix's ergonomics (not capability)
  fall short.
- **Diffs** are computed in-process with the **`similar`** crate over the HEAD /
  index / worktree blob bytes, producing a structured model that drives both
  unified and side-by-side rendering.
- **Mutations** (stage / unstage / reset) **shell out to `git`** (`git add`,
  `git restore --staged`, `git restore` / `git checkout`). It is rock-solid and
  avoids gix's less-mature index-write porcelain. Keep these shell-outs confined
  to `git/ops.rs` and documented there; a future iteration can move them to pure
  gix once that porcelain matures.

## Library preferences

Prefer pure-Rust crates. Current set: `ratatui` + `crossterm` (TUI), `gix`
(git reads), `similar` (diff), `syntect` with `default-fancy` (pure-Rust regex
syntax highlighting), `serde` + `toml` (config/themes), `directories` (paths),
`clap` (CLI), `anyhow`/`thiserror` (errors), `tracing` (+ file appender) logging.
Adding a dependency: name the constraint, prefer pure-Rust, keep wrappers small.

## Toolchain

Rust **1.97.1**, pinned in `rust-toolchain.toml` and `.mise.toml`. `.cargo/config.toml`
enables the MSRV-aware resolver (`incompatible-rust-versions = "fallback"`).
Python **3.13** (docs site only) is pinned in `.python-version` and `.mise.toml`.

> Note: the project initially pinned 1.85.0 (mirroring roost) but the mid-2026
> ecosystem — gix 0.84, etc. — needs a newer compiler, so strix tracks current
> stable. `mise install` / rustup will fetch 1.97.1 automatically.

## Style

- Flat module layout, concrete types until duplication forces an interface. No
  `Manager`, `Coordinator`, `Service`, `Helper` — name things for what they are.
- Errors are returned, not logged-and-swallowed. Log at the boundary that handles
  them.
- Tests live in `tests/*_test.rs`. Two kinds: `TestBackend` render assertions
  (build an `App`, `dump_frame`, assert on the text grid) and temp-repo
  integration tests for the git layer (`git init` a `tempfile::tempdir`, exercise
  the ops, assert).
- Default to no comments. Add one only when the *why* is non-obvious — a hidden
  constraint, a workaround, a tricky invariant. Don't restate what the code says.
- No `// TODO` in committed code. Do it, file it, or leave a `// XXX:` for a known
  dead-end.

## Troubleshooting

- **Logs**: `~/Library/Logs/strix/strix.log` (macOS), `$XDG_STATE_HOME/strix/strix.log`
  (Linux). Set `STRIX_LOG=debug` (same syntax as `RUST_LOG`) to raise verbosity.
  The TUI can't log to stdout, so the file appender is the way to see what
  happened.
- **See a frame without a terminal**: `cargo run -- --dump-frame [--width W --height H]`
  renders one frame against the current repo and prints it as text. This is the
  primary way to inspect the UI in tests and headless runs.
- **Build**: `cargo build`; `make check` runs fmt + clippy + tests.

## Docs

**Not part of `make check`.** The docs site has its own toolchain (uv/Python)
and its own CI workflows; the Rust gates do not cover it, and it does not need
to run for a change that touches neither. Run it for commits touching `docs/`,
`zensical.toml`, `pyproject.toml`, `uv.lock`, `.python-version`, or either docs workflow — both
workflows trigger on those shared inputs (and each additionally on its own
file), because a dependency or lockfile change can break the build just as
easily as a content change:

```bash
make docs            # uv run --locked zensical build --strict
make docs-serve      # preview on http://127.0.0.1:7071
```

The site is [Zensical](https://zensical.org) (not MkDocs — migrated 2026-08),
configured in `zensical.toml`, built into `site-build/`. `--strict` fails on
broken links and anchors and is what both CI workflows run, so run it locally
before pushing docs changes. Note `zensical serve --strict` is unsupported;
verify strictness via `build`.

The look comes from the shared
[stridelabs-docs-theme](https://github.com/charliek/stridelabs-docs-theme)
package, pinned by tag in `pyproject.toml`. Palette, fonts and feature toggles
live there, not here — do not add `theme.palette`, `theme.features`, or a
`[project.theme.font]` table to `zensical.toml`. The last is the sharp edge: it
re-enables Zensical's Google Fonts `<link>` on every page while the theme's
self-hosted faces keep loading anyway.

Two gotchas worth knowing: Zensical **silently ignores unknown config keys**
even under `--strict`, so a green build does not prove a config edit did what
you meant; and the `pymdownx.emoji` callables live in the
`zensical.extensions.emoji` namespace — the Material for MkDocs
`material.extensions.emoji` namespace aborts the build.
