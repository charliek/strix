use std::path::PathBuf;

use clap::{Parser, Subcommand, ValueEnum};

/// A focused, polished TUI for staging changes and viewing diffs.
#[derive(Debug, Parser)]
#[command(name = "strix", version, about)]
pub struct Cli {
    /// Path to the git repository (defaults to the current directory).
    ///
    /// A bare `strix <name>` opens that directory; the subcommand names (e.g.
    /// `diff`) take precedence, so use `strix ./diff` to open a directory named
    /// `diff`.
    pub path: Option<PathBuf>,

    #[command(subcommand)]
    pub command: Option<Command>,

    /// Theme for this run: a built-in preset (tokyo-night, dark, light,
    /// catppuccin, gruvbox) or a file in ~/.config/strix/themes/.
    #[arg(long, global = true)]
    pub theme: Option<String>,

    /// Render a single frame to stdout as text, then exit (debugging aid).
    #[arg(long, global = true)]
    pub dump_frame: bool,

    /// Terminal width to use with --dump-frame.
    #[arg(long, global = true, default_value_t = 120, requires = "dump_frame")]
    pub width: u16,

    /// Terminal height to use with --dump-frame.
    #[arg(long, global = true, default_value_t = 40, requires = "dump_frame")]
    pub height: u16,
}

/// A strix subcommand. The root (no subcommand) is the status TUI; each
/// subcommand is a distinct entry point (the review-workflow track adds more).
#[derive(Debug, Subcommand)]
pub enum Command {
    /// Review a branch range (a base…head diff), GitHub-PR style — or, with no
    /// RANGE, open the working-tree Status surface.
    ///
    /// RANGE is `BASE` (⇒ merge-base(BASE, HEAD)..HEAD), `A...B`
    /// (⇒ merge-base(A, B)..B), or `A..B` (a direct comparison). An empty side
    /// means HEAD (`main..` ≡ `main..HEAD`). Bare `strix diff` (no positionals)
    /// opens Status instead of a review. A lone positional is always taken as
    /// RANGE (`strix diff main` reviews `main`) — there is no path-only
    /// `strix diff PATH` form; use bare `strix PATH` for that.
    Diff {
        /// The range to review; omit to open the working-tree Status surface.
        range: Option<String>,
        /// Path to the git repository (defaults to the current directory).
        path: Option<PathBuf>,
    },

    /// Read and edit review comments for the checked-out branch (agent-facing).
    ///
    /// Every action operates on the current HEAD branch's inbox. Machine output
    /// is JSON on stdout (`--json`); diagnostics go to stderr and any failure
    /// exits non-zero (plan §3.3).
    Comment {
        #[command(subcommand)]
        action: CommentAction,
        /// Path to the git repository (defaults to the current directory).
        path: Option<PathBuf>,
    },

    /// Manage the bundled agent skill (`strix-review`).
    ///
    /// Run `strix skill install` to install or refresh the skill for your agents.
    /// Neither action requires a git repository.
    Skill {
        #[command(subcommand)]
        action: Option<SkillAction>,
    },
}

/// A `strix skill` action.
#[derive(Debug, Subcommand)]
pub enum SkillAction {
    /// Install or refresh strix-review in ~/.agents/skills and link it into ~/.claude/skills.
    Install(InstallArgs),
    /// Show whether the installed skill was edited or is outdated. Reads only.
    Status {
        /// Look in the current directory instead of your home directory.
        #[arg(long)]
        project: bool,
        /// Print one JSON result or error on stdout.
        #[arg(long)]
        json: bool,
    },
    /// Remove the skill that strix installed, and the Claude Code link to it.
    ///
    /// A copy that strix did not write stays, even with --force.
    Uninstall {
        /// Remove it from the current directory instead of your home directory.
        #[arg(long)]
        project: bool,
        /// Remove a copy that was edited, or that might have been.
        #[arg(long)]
        force: bool,
        /// Print one JSON result or error on stdout.
        #[arg(long)]
        json: bool,
    },
    /// Write the bundled `strix-review` skill to the data directory and print
    /// its absolute path (overwritten each run, so it tracks this binary).
    ///
    /// The location is `<data_dir>/strix/skills/strix-review/SKILL.md`, where
    /// `data_dir` is `$STRIX_DATA_DIR` if set to a non-empty value (an empty
    /// value counts as unset), else the platform data directory; a relative
    /// `$STRIX_DATA_DIR` is resolved against the current directory.
    Path {
        /// Emit `{"path": "…"}` on stdout instead of the bare path.
        #[arg(long)]
        json: bool,
    },
}

#[derive(Debug, clap::Args)]
pub struct InstallArgs {
    /// Install in the current directory instead of your home directory.
    #[arg(long)]
    pub project: bool,
    /// Create the Claude Code symlink (default for user installs).
    #[arg(long, conflicts_with = "no_claude")]
    pub claude: bool,
    /// Leave Claude Code skills alone (use this with the strix plugin).
    #[arg(long)]
    pub no_claude: bool,
    /// Replace unmanaged directories, files or foreign symlinks at either destination.
    #[arg(long)]
    pub force: bool,
    /// Print one JSON result or error on stdout.
    #[arg(long)]
    pub json: bool,
}

/// Which review surface a `strix comment` action targets (plan §3.3).
///
/// `All` is accepted by `list`/`clear` only — `add` always creates exactly one
/// comment, in exactly one scope, so `--scope all` there is a usage error.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum ScopeArg {
    /// The uncommitted working tree (the net HEAD-vs-worktree diff).
    Worktree,
    /// The branch's active reviewed range (the last `strix diff <range>`).
    Range,
    /// Both scopes together.
    All,
}

/// A `strix comment` action. All act on the current HEAD branch key.
#[derive(Debug, Subcommand)]
pub enum CommentAction {
    /// List this branch's comments, re-anchoring/sweeping the requested scope
    /// first so the result is never stale (plan §3.3).
    ///
    /// Defaults to `worktree` when the repository has uncommitted changes (the
    /// common agent case), else to the branch's active reviewed range.
    List {
        /// Which scope to list: `worktree`, `range`, or `all`.
        #[arg(long, value_enum)]
        scope: Option<ScopeArg>,
        /// Emit the machine-readable JSON contract instead of a plain table.
        #[arg(long)]
        json: bool,
    },
    /// Add an agent-authored comment anchored to a line of a file's diff.
    ///
    /// Exactly one of `--old-line` / `--new-line` selects the side; both must be
    /// ≥ 1. `--text` must be non-empty after trimming (its raw bytes, newlines
    /// included, are stored verbatim). Defaults to `--scope worktree`, stamping
    /// the current HEAD as the comment's baseline.
    Add {
        /// The file's new-side path, as listed in the review.
        #[arg(long)]
        file: String,
        /// Anchor to this 1-based line on the old (base) side.
        #[arg(long)]
        old_line: Option<usize>,
        /// Anchor to this 1-based line on the new (head) side.
        #[arg(long)]
        new_line: Option<usize>,
        /// The comment body (stored raw; may contain newlines).
        #[arg(long)]
        text: String,
        /// Which scope to add to: `worktree` (default) or `range`.
        #[arg(long, value_enum)]
        scope: Option<ScopeArg>,
        /// The range a `--scope range` comment anchors to; defaults to the
        /// branch's active reviewed range. One of the two is required for range
        /// scope — it is an error to give neither.
        #[arg(long)]
        range: Option<String>,
        /// Emit the machine-readable JSON contract instead of the new id.
        #[arg(long)]
        json: bool,
    },
    /// Remove one comment by id from this branch. Crosses scopes: ids are
    /// store-global, so this works regardless of the comment's scope.
    Rm {
        /// The id to remove (from `list`).
        id: u64,
        /// Emit the machine-readable JSON contract.
        #[arg(long)]
        json: bool,
    },
    /// Remove comments from this branch. A scope is required — `clear` never
    /// implicitly wipes everything.
    Clear {
        /// Which scope to clear: `worktree`, `range`, or `all`.
        #[arg(long, value_enum)]
        scope: Option<ScopeArg>,
        /// Shorthand for `--scope all`.
        #[arg(long)]
        all: bool,
        /// Emit the machine-readable JSON contract.
        #[arg(long)]
        json: bool,
    },
    /// Drop inboxes for branches/commits that no longer exist.
    Gc {
        /// Emit the machine-readable JSON contract.
        #[arg(long)]
        json: bool,
    },
}

impl Cli {
    /// The repository path and, for a review subcommand, the range to resolve.
    /// The path is taken from the active subcommand when present, else the root
    /// positional.
    pub fn target(&self) -> (Option<PathBuf>, Option<String>) {
        match &self.command {
            Some(Command::Diff { range, path }) => (path.clone(), range.clone()),
            Some(Command::Comment { path, .. }) => (path.clone(), None),
            Some(Command::Skill { .. }) => (None, None),
            None => (self.path.clone(), None),
        }
    }

    /// Parse from an explicit argument vector (including argv[0]). A thin wrapper
    /// over clap's `try_parse_from` so integration tests can exercise argument
    /// parsing without depending on clap directly.
    pub fn try_parse(args: &[&str]) -> Result<Cli, clap::Error> {
        <Cli as Parser>::try_parse_from(args)
    }
}
