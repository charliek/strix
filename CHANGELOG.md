# Changelog

All notable changes to strix are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project aims to
follow [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

Each release below is headed by a `## vX.Y.Z` entry added by
`/release-workflows:release`; `release.yml` turns that section into the GitHub
Release notes.

## v0.1.3 — 2027-01-01

Adds `strix skill status` and `strix skill uninstall`, so the bundled skill can
be checked and removed as well as installed. Merged via #49, #51 and #52.

### Added
- **`strix skill status`** (#49, #51) — says whether the installed copy is
  missing, managed or someone else's, whether it was edited since strix wrote
  it, and whether it is behind this strix. `--json` adds the commands that
  update and remove it; `--project` looks in the current repository.
- **`strix skill uninstall`** (#49, #51, #52) — removes the copy and its Claude
  Code link. An edited copy needs `--force`, which also removes one with files
  it can't read; a copy strix didn't write always stays. Without `--force` it
  deletes only what it checked, so a file added meanwhile is kept.

### Changed
- **`.strix-managed` marker** (#49) — gains a last line, a SHA-256 over the
  skill's files. `strix skill install` adds it to a copy from v0.1.2, which then
  reads as updated.

## v0.1.2 — 2026-12-20

Adds `strix skill install` following the shared cross-agent CLI skill
convention, aligns the Claude plugin version with CLI releases, and includes
security and Arch/Omarchy documentation updates. Merged via #44, #45, and #47.

### Added
- **Cross-agent skill installer (`strix skill install`)** (#47) — embeds
  `skills/strix-review/SKILL.md` in the binary and installs/refreshes a single
  managed copy under `~/.agents/skills/strix-review/` (`.strix-managed` marker)
  with a per-skill relative symlink at `~/.claude/skills/strix-review`,
  supporting `--no-claude`, `--project`, `--claude`, `--force`, and `--json`
  with four-phase preflight, atomic swaps, rollback identity verification, and
  Claude plugin overlap advisory (`strix skill path` remains supported).

### Changed
- **Release plugin alignment & docs** (#44, #47) — `scripts/release/update-version.sh`
  now keeps `.claude-plugin/plugin.json` aligned with the CLI version; updated
  CLI reference, review-loop guide, and Arch/Omarchy install instructions.

### Fixed
- **Security dependency update** (#45) — updated `serde_json` to address
  security advisories.

## v0.1.1 — 2026-12-06

A maintenance release: a security fix in a shipped dependency, a round of
dependency upgrades, and Arch Linux packages. No user-facing behaviour changes.
Merged via #41 and #43.

### Added
- **Arch Linux packages** (#41) — each release now also ships `x86_64` and
  `aarch64` `.pkg.tar.zst` packages beside the `.deb`s. They install
  `/usr/bin/strix` and depend on `git`.

### Changed
- **Dependency upgrades** (#43) — gix 0.91, ratatui 0.30 (crossterm 0.29),
  notify 9.0 with notify-debouncer-mini 0.8, and a semver-compatible refresh of
  the rest of `Cargo.lock`. Rendered frames were checked against v0.1.0
  and match exactly. The one visible difference is the wording of the error
  for an unknown revision (`strix diff nosuchref`); its exit code is unchanged.
- **Docs toolchain** (#43) — zensical 0.1.5, with the docs build's Python
  pinned to 3.13 in `.python-version`.

### Fixed
- **Security: quick-xml denial of service** (#43) — quick-xml, pulled in via
  syntect's plist support, moves from 0.39.4 to 0.42.0, fixing
  RUSTSEC-2026-0194 (quadratic time on duplicate attributes) and
  RUSTSEC-2026-0195 (unbounded namespace allocation). Also picks up the
  gix-packetline fix for GHSA-2vh6-hw4j-32ww and drops the crates behind the
  lru, heapless, memmap2, faster-hex and anyhow unsoundness advisories.
- **Auto-refresh keeps catching finished writes under notify 9** (#43) — the new
  debouncer drops access events by default, including the "file closed after
  writing" event the watcher relies on; strix now asks for it explicitly.

## v0.1.0 — 2026-09-11

History becomes a full review surface — a commit's files flow past as one
continuous stream with their own cursor — the diff stream's file headers get the
polish issue #20 asked for, and auto-refresh becomes a feature worth leaving on
rather than one to switch off. Merged via #21, #23, #24, #29, #31, #32, #33
and #38.

### Added
- **History joins the cross-file scroll stream** (#19) — with cross-file scroll
  (`f`) on, reading a commit's files top to bottom no longer clamps at each
  file's edge: they flow past continuously, each led by its own inline header,
  exactly as Status and Review already did. The commit's `●` details row stays
  deliberately *outside* the stream and keeps its plain paragraph scrolling, so
  the message still scrolls with `j`/`k`, `g`/`G` and the wheel in the state
  the view opens in.
- **History's diff pane has a cursor** (#19) — all three views now share one input
  model instead of History reusing the rendering alone. With the diff focused,
  `j`/`k` walk the cursor (across files, when a strip is drawn), `g`/`G` jump to
  the current file's first and last target, Ctrl-d/Ctrl-u move a half page, a
  click places it, and a double-click on a neighbouring file's header converges
  on that file.
- **A rule row separates files in the stream** (#20) — every file below the
  first now leads with a `─` rule above its header band, so a boundary reads
  while scrolling instead of relying on the band alone. The first file keeps
  the band only; it separates nothing.
- **`Docs PR Build` workflow.** Docs previously built only on push to `main`,
  and without `--strict`, so a broken link or heading anchor could land on
  `main` and be caught at deploy time or not at all. Both workflows now build
  `--strict` and watch `uv.lock`.

### Changed
- **The diff stream's file-header band is restyled** (#20) — still one physical row,
  but now a bar in the file's marker tone at column 0, the bold marker, the
  directory prefix dimmed, the basename bold on its own chip, and the `+a −d`
  counts flush right. Binary files put `(binary)` in the same slot. An over-long
  directory prefix is now cut from the *left*, so the directory nearest the name
  survives. The review and history file lists are deliberately unchanged — a
  chip reads as noise in a 30-column list. Two new theme tokens
  (`file_header_bg`, `file_header_chip_bg`) back it, with every preset's values
  constraint-solved so the band and chip stay distinguishable from the pane
  background, the filler and the cursor row on all five presets.
- **Selecting a large commit is no longer slow** (#26) — listing a commit's changed
  files ran a full in-process diff per file just to get its `+/-` counts. It is
  now two `git diff-tree` passes joined by path. A synthetic 1500-file commit
  went from roughly 211ms to 35ms.
- **A refresh that changes nothing no longer re-walks the commit graph** (#37) —
  History reads a cheap key (HEAD, the refs, the shallow boundary) first and
  walks only when it actually moved. Refs moving on their own just re-badge the
  graph. Entering History also picks up a commit made while another view was up,
  which it previously missed.
- **Docs site migrated from Material for MkDocs to
  [Zensical](https://zensical.org)**, the successor from the same team.
  Material entered maintenance mode in November 2025 and now warns on every
  build that MkDocs 2.0 will remove the plugin and theming systems with no
  migration path. `mkdocs.yml` is replaced by a native `zensical.toml`;
  documentation content is unchanged.

  The look now comes from the shared
  [stridelabs-docs-theme](https://github.com/charliek/stridelabs-docs-theme)
  package rather than per-repo config, so restyling every site is a version
  bump instead of an edit in each repo. Fonts are self-hosted by the theme, so
  the site no longer requests anything from `fonts.googleapis.com` or
  `fonts.gstatic.com`.

  Verified against the pre-migration build: identical 11-page set and all 89
  heading anchors preserved, so existing deep links still resolve. Page
  `<title>` now derives from the page `<h1>` rather than the nav label, which
  is the one intentional difference.

### Fixed
- **The file watcher no longer wakes itself** (#34) — on Linux, inotify reported
  strix's own `.git` reads back to it as open events, so every refresh scheduled
  the next one and an idle session reloaded several times a second, forever.
  Events are now filtered by kind before the debounce window. An idle release
  binary logs **zero** refresh signals over ten seconds, where it previously
  logged a steady stream. This is what made `auto_refresh = false` the
  recommended setting; it no longer is.
- **A no-op refresh no longer drops the diff cursor** (#35) — walking the
  cursor into a following file in Status or Review, then having anything at all
  touch the working tree, used to snap it back to the selected file. The cursor
  now survives unless its *own* file changed, was staged, or was pushed out of
  the window — which is how History already behaved. A divergent cursor holds
  its row through a sustained stream of unrelated file saves.
- **Toggling the Changes panel no longer swallows the first keypress** (#28) —
  hiding or showing the panel (`b`), and dragging the divider, changed the diff
  pane's width before any frame recorded it, so the section cache was keyed
  with a width the next frame did not draw. The pane width now derives from the
  panel state rather than the last frame, so the first frame after a toggle
  draws the full strip and the first `j` moves.
- **History no longer crashes on a very short terminal** — the committed pane's
  height clamped against a floor that could sit above its own ceiling once the
  left column was too short for both panes, and any terminal of five rows or
  fewer panicked the view. It now renders degraded instead.
- **Fixed the docs header lockup overlapping the site title in the mobile
  drawer.** Behind the hamburger menu on a phone, the divider and project icon
  painted on top of the site name. Zensical sizes that drawer slot for a single
  glyph, so the wider lockup overflowed it. Fixed upstream in
  [stridelabs-docs-theme](https://github.com/charliek/stridelabs-docs-theme)
  v0.2.2; this bumps the pin. Desktop was never affected.

### Internal
- **Toolchain tracks Rust 1.97.1**, up from 1.96.0, pinned in
  `rust-toolchain.toml` and `.mise.toml` with `Cargo.toml`'s `rust-version`
  raised to match. `Cargo.lock` is unchanged, so the bump did not shift
  dependency resolution.
- **Git-layer cost counters** (#27) — `Repo` now counts subprocess attempts,
  object-lookup attempts, spec-diff requests and commit walks, so per-action
  cost is asserted by regression tests rather than measured by hand. Selecting a
  commit is pinned at zero diffs and zero blob reads; a no-op refresh is pinned
  at one `git status` in Status and no diff work at all in Review.
- **Coverage that every class of change reaches the screen** (#36) — a watcher
  filter is exactly the kind of change that can silently stop an edit, a stage,
  a commit, a branch switch or an agent's comment from showing up. Each now has
  a test joining the filesystem event to the rendered frame, and they caught a
  deliberately over-aggressive filter during development.

## v0.0.7 — 2026-07-26

Milestones 11–13 — the diff pane becomes one continuous stream: files flow past
with their own inline headers, the cursor can walk ahead of the selection into a
following file, and a neighbouring file's comment boxes are live. Merged via #15,
#16 and #18.

### Added
- **The keyboard walks the stream** — with cross-file scroll (`f`) on,
  `j`/`k` and Ctrl-d/u no longer stop at a file's edge: they step the cursor
  into the next (or previous) file directly, through however many short
  files a single press's residual reaches, while the file list's selection
  and the border title stay on the original file until the view actually
  scrolls past the boundary — the boundary itself stays visible rather than
  teleporting. Stepping back past the *first* row of the selected file flips
  immediately to the previous file instead (a previous file can never render
  below the one you started on).
- **Actions follow the cursor's file** — `c`, `X`, stage/unstage/toggle, and
  discard now act on whichever file the cursor is actually on, converging
  the selection to it first if you've walked or clicked into a neighboring
  file. An ineligible target (a hunk header, a binary file, …) still just
  flashes, without moving the selection.
- **Strip comment boxes are fully interactive** — a neighboring file's
  comment boxes in the stream now support `[x]` delete and double-click
  edit, matching the selected file's boxes.

### Changed
- **Cross-file scroll is now continuous** — with `f` on, scrolling past a
  file's diff no longer clamps then teleports: the next (or previous) file's
  header row slides continuously into view, and the border title swaps the
  moment its header passes one row above the top, with no arm-then-hop pause.
  Several small files can be visible in the viewport at once, each led by its
  own inline header (marker, path, `+a −d` or `(binary)`); a short last file
  still stops the wheel at its edge (classic sticky-header behaviour), and
  per-file diffs stay lazy — only the files the window actually shows are
  computed.
- **Clicking a neighboring file's row now places the cursor instead of
  selecting the file** — previously such a click selected that file and
  jumped the view to its top. The click now moves nothing else (no flip, no
  reveal, no selection or title change); the file is only selected once you
  act on it (stage, comment, etc.), consistent with the keyboard walk above.

### Internal
- **Less cache churn while editing** — the diff pane's per-file section cache is
  now retired exactly once per mutation. Typing in the comment editor no longer
  discards every neighbouring file's computed diff and re-reads it on the next
  frame.
- Dead click-routing types (`HitRegion`, `LayoutRow.hit`) removed, and test
  helpers duplicated across ~20 suites consolidated into `tests/common`.

## v0.0.6 — 2026-07-24

Milestone 10 — diff-review ergonomics: line wrapping, scrolling across files and
across long lines, a broader syntax set, and a more complete View menu. Merged
via #14 (plus the #13 filler follow-up).

### Added
- **Line wrapping** — long diff lines wrap instead of truncating, in both unified
  and side-by-side views. Off by default; toggle with `w` or the **View** menu
  (`wrap_lines`, persisted). A wrapped line stays one unit for the cursor,
  selection, clicks, and scroll-into-view; continuation rows carry a blank gutter.
- **Cross-file scroll** — scrolling past the bottom of one file's diff advances to
  the next file (and past the top to the previous), keeping the changes panel in
  sync. Off by default; toggle with `f` or the **View** menu (`cross_file_scroll`,
  persisted). Applies in the Status and Review surfaces; per-file diffs stay lazy.
- **Horizontal scroll** — trackpad left/right scrolls long lines sideways when
  wrapping is off; gutters and comment boxes stay put. (Terminals that don't emit
  horizontal wheel events simply won't trigger it.)
- **Wider syntax highlighting** — Kotlin, TypeScript / TSX, Swift, TOML,
  Dockerfile, Zig, Dart, Nix and more now highlight, via the `two-face` syntax
  set. Bare filenames like `Dockerfile` and aliases (`.mjs`/`.cjs`, `.tmpl`) are
  recognised too.
- **Changes panel** entry in the **View** menu — the panel toggle (`b`) is now
  also a menu row.

### Changed
- **Side-by-side empty-column filler** is neutralized (#13): the column opposite a
  pure addition / deletion renders as plain background again, dropping the tint
  introduced in v0.0.5.

## v0.0.5 — 2026-07-21

Milestone 9 — the top menu bar (completing the hunk-inspired review track) plus a
polish batch. Merged via #12.

### Added
- **Top menu bar** — a mouse-first menu bar integrated into the header with two
  dropdowns: **View** (unified / side-by-side, line numbers, Status / History)
  and **Theme** (pick from the available themes). Click a title to open; navigate
  an open menu with the arrows / Tab / Enter / Esc. Visible by default
  (`menu_bar = false` disables it), toggled with `m` (the remappable
  `toggle-menu-bar` action); menu changes persist to `config.toml`.
- **Native Shift+Enter** in the comment editor — strix now enables a terminal
  keyboard-enhancement protocol, so Shift+Enter inserts a newline on terminals
  that support it (Ctrl-J and Alt+Enter remain as fallbacks).
- **Side-by-side gutter tint** — in split view the empty column opposite a *pure*
  addition / deletion is now shaded (dim green / dim red) instead of flat
  background, so the changed region reads as anchored. New themable `add_gutter` /
  `del_gutter` colours (all presets + custom themes; unset inherits the preset).

### Changed
- **`strix diff` with no range** now opens the working-tree Status surface (the
  same view as bare `strix`). `strix diff <range> [path]` is unchanged; a lone
  positional is still always a range.

## v0.0.4 — 2026-07-20

Release-pipeline fix. **No functional changes to strix** — the binary is
identical to v0.0.3.

### CI
- `finalize-release` now passes `-R "${GITHUB_REPOSITORY}"` to `gh release edit`.
  The job has no checkout, so `gh` couldn't infer the repo (`fatal: not a git
  repository`) and exited 1 — which skipped the Homebrew formula update and the
  apt republish for v0.0.3. This release republishes both through the fixed
  pipeline (the v0.0.3 GitHub release itself, with its assets, shipped fine).

## v0.0.3 — 2026-07-20

The review-workflow track: strix becomes the review surface for agent-written
code. Everything merged since v0.0.2 (milestones 5–8).

### Added
- **Branch / range review** — `strix diff <base>` opens a read-only review of a
  changeset against its merge-base (three-dot default), live-updating as the
  branch tip moves.
- **Review comments** — leave inline comments on a reviewed diff in the TUI; an
  agent reads and addresses them via `strix comment list|add|rm|clear|gc --json`
  (branch-scoped inbox in `<common_dir>/strix/comments.json`, ±10-line honest
  re-anchoring). Ships the `strix-review` agent skill + `strix skill path`.
- **Working-tree comments** — comment on *uncommitted* code in bare `strix`.
  Comments anchor to the net `HEAD→worktree` diff and follow a baseline-OID
  lifecycle: a note clears itself when its fix is committed, and goes `stale`
  (surfaced, not deleted) if the line drifts under an unchanged `HEAD`.
- **Rich comment UI** — inline bordered comment **boxes** with an in-place
  multi-line **editor** (newline via Shift+Enter, Ctrl-J, or Alt+Enter;
  bracketed paste), **double-click** to add/edit, `[x]` to delete, and a
  dedicated `X` delete key. Side-by-side **word-level diff emphasis** highlights
  the changed spans of a modified pair (`add_emph`/`del_emph`, themable).
- **CLI** — `strix comment --scope worktree|range|all` (+ `--range`), defaulting
  to worktree in a dirty repo, with a headless re-anchor/sweep so `list` isn't
  stale.
- Line-numbers toggle (`n`), runtime theme cycling (`t`), and config write-back
  for `t`/`d`/`n` (preserves comments/unknown keys, never clobbers invalid config).

### Changed
- The **Status diff pane** now always shows the selected file's net
  `HEAD→worktree` change (labeled `pending · HEAD→worktree`) instead of the
  section-scoped HEAD-vs-index / index-vs-worktree diff, so comments render on
  the diff they anchor to. The Changes list keeps its staged/unstaged sections;
  the pane is identical to before for any file that is only staged or only
  unstaged.
- The comments store is now **version 2** (adds per-comment `scope`/`base`/`stale`).
  A version-1 store from earlier builds is backed up to `comments.json.v1.bak`
  and reset on first load — **prior comments are dropped** (a one-time upgrade).
- `x` no longer deletes a comment (it stays a staging key); use `X`.

### Docs
- Full docs + in-app Help overlay coverage for the review track: branch review,
  the human/agent comment loops (committed range and pre-commit worktree),
  keybindings, the `strix comment` CLI + JSON contract, theming
  (`add_emph`/`del_emph`), and the row-model / net-worktree / sweep architecture.

### CI
- `pull_request` trigger broadened so stacked PRs (non-`main` bases) also get CI.

## v0.0.2 — 2026-05-31

### Added
- **History view.** Toggleable second view (`i` / `1` / `2`, `Esc` to leave)
  with a colored branch/merge rail graph of the current branch on the bottom
  left, the selected commit's changed files on the top left, and either commit
  details (`git show`-style) or the file's diff vs its first parent on the
  right. The vertical split bar resizes the left column vs the diff; a new
  draggable horizontal divider resizes the file list vs the graph. `b`
  collapses the entire left column, just as it does in the status view.

### Docs
- Homebrew + apt install methods documented.
- History view coverage added across keybindings, usage, index, README,
  configuration, and architecture.
- Retired the original planning doc (`docs/spec.md`); folded its still-relevant
  non-goals and performance targets into `docs/reference/architecture.md`.

### CI
- Bumped `create-github-app-token` v2 → v3 (Node 24).

## v0.0.1 — 2026-05-30

First release. strix is a focused, polished terminal UI for the two git
operations done most often: staging changes and viewing diffs.

### Added
- Staging panel — stage, unstage, and discard changes; repository status read via
  `git status --porcelain`.
- Diff viewing — unified and side-by-side modes with synced scrolling and syntax
  highlighting.
- First-class mouse *and* keyboard control, including a draggable Changes/Diff
  split bar and a key to collapse the Changes panel for a full-width diff.
- Themes and configurable keybindings.
- Auto-refresh — the view updates live on filesystem and git changes.
- Help overlay and error toasts.

<!-- New release sections are inserted above this line. -->
