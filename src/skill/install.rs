//! Inspect both destinations before creating any directories. Resolve parents
//! physically for dotfiles layouts, but never resolve a leaf we may replace.

pub(super) mod status;
mod transaction;

use std::fs::{self, File, Metadata};
use std::io::{ErrorKind, Read};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use anyhow::{ensure, Context, Result};
use rustix::fs::{open, Mode, OFlags};
use serde::Serialize;
use serde_json::Value;

use super::{NAME, SKILL_MD};
use crate::cli::InstallArgs;

const VERSION: &str = env!("CARGO_PKG_VERSION");
const MARKER: &str = ".strix-managed";

/// What an install writes.
fn files() -> [(&'static str, String); 2] {
    [
        ("SKILL.md", SKILL_MD.to_owned()),
        (MARKER, status::marker()),
    ]
}

#[derive(Serialize)]
struct Report {
    skill: &'static str,
    version: &'static str,
    scope: &'static str,
    status: &'static str,
    dir: PathBuf,
    files: [&'static str; 1],
    #[serde(skip_serializing_if = "Option::is_none")]
    link: Option<PathBuf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    target: Option<PathBuf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    note: Option<String>,
}

fn install_root(project: bool) -> Result<PathBuf> {
    let base = if project {
        std::env::current_dir().context("reading current directory")?
    } else {
        PathBuf::from(std::env::var_os("HOME").context("HOME is unset")?)
    };
    ensure!(base.is_absolute(), "expected an absolute install root");
    Ok(base)
}

pub(super) fn run(args: &InstallArgs) -> Result<()> {
    let base = install_root(args.project)?;
    let report = install(&base, args)?;
    if args.json {
        println!("{}", serde_json::to_string(&report)?);
    } else {
        println!(
            "{} {} ({}) at {}",
            report.status,
            NAME,
            report.scope,
            report.dir.display()
        );
        if let (Some(link), Some(target)) = (report.link, report.target) {
            println!("  {} -> {}", link.display(), target.display());
        }
        if let Some(note) = report.note {
            eprintln!("note: {note}");
        }
    }
    Ok(())
}

struct Destination {
    path: PathBuf,
    physical: PathBuf,
    previous: Option<Metadata>,
}

fn inspect(path: &Path) -> Result<Option<Metadata>> {
    match path.symlink_metadata() {
        Ok(meta) => Ok(Some(meta)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| format!("inspecting {}", path.display())),
    }
}

fn same(a: &Metadata, b: &Metadata) -> bool {
    (a.dev(), a.ino()) == (b.dev(), b.ino())
}

impl Destination {
    fn new(base: &Path, root: &str, project: bool) -> Result<Self> {
        let mut physical = base
            .canonicalize()
            .with_context(|| format!("resolving {}", base.display()))?;
        for part in [root, "skills"] {
            physical.push(part);
            if let Some(meta) = inspect(&physical)? {
                if meta.is_symlink() {
                    ensure!(
                        !project,
                        "refusing symlinked project parent {}",
                        physical.display()
                    );
                    physical = physical
                        .canonicalize()
                        .with_context(|| format!("resolving {}", physical.display()))?;
                }
                ensure!(
                    physical.is_dir(),
                    "{} is not a directory",
                    physical.display()
                );
            }
        }
        physical.push(NAME);
        let path = base.join(root).join("skills").join(NAME);
        let previous = inspect(&physical)?;
        Ok(Self {
            path,
            physical,
            previous,
        })
    }

    fn parent(&self) -> &Path {
        self.physical.parent().unwrap()
    }

    fn overlaps(&self, other: &Self) -> Result<bool> {
        if self.physical.starts_with(&other.physical) || other.physical.starts_with(&self.physical)
        {
            return Ok(true);
        }
        Ok(
            matches!((inspect(self.parent())?, inspect(other.parent())?), (Some(a), Some(b)) if same(&a, &b)),
        )
    }

    fn unmanaged(&self, force: bool) -> Result<bool> {
        ensure!(
            force,
            "{} is unmanaged, use --force to replace it",
            self.path.display()
        );
        Ok(false)
    }

    fn current(&self, force: bool) -> Result<bool> {
        let Some(meta) = &self.previous else {
            return Ok(false);
        };
        if !meta.is_dir() {
            return self.unmanaged(force);
        }
        let files = files();
        let mut marker = false;
        let mut current = 0;
        for entry in fs::read_dir(&self.physical)? {
            let entry = entry?;
            let Some((name, expected)) = files.iter().find(|(name, _)| entry.file_name() == *name)
            else {
                return self.unmanaged(force);
            };
            if !entry.file_type()?.is_file() {
                return self.unmanaged(force);
            }
            let bytes = read_regular(&entry.path(), 4 << 20, false)?;
            if *name == MARKER {
                marker = status::is_marker(&bytes);
            }
            if bytes == expected.as_bytes() {
                current += 1;
            }
        }
        if !marker {
            return self.unmanaged(force);
        }
        Ok(current == files.len())
    }
}

fn read_regular(path: &Path, limit: u64, follow: bool) -> Result<Vec<u8>> {
    let mut flags = OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NONBLOCK;
    if !follow {
        flags |= OFlags::NOFOLLOW;
    }
    let file = File::from(open(path, flags, Mode::empty())?);
    let meta = file.metadata()?;
    ensure!(
        meta.is_file() && meta.len() <= limit,
        "expected a regular file up to {limit} bytes"
    );
    let mut bytes = Vec::new();
    file.take(limit + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 <= limit, "file exceeds {limit} bytes");
    Ok(bytes)
}

fn plugin_enabled(home: &Path) -> Option<bool> {
    let bytes = read_regular(&home.join(".claude/settings.json"), 1 << 20, true).ok()?;
    let settings: Value = serde_json::from_slice(&bytes).ok()?;
    Some(
        settings["enabledPlugins"]
            .as_object()?
            .iter()
            .any(|(key, value)| key.split('@').next() == Some("strix") && value == true),
    )
}

fn relative_target(from: &Path, to: &Path) -> PathBuf {
    let common = from
        .components()
        .zip(to.components())
        .take_while(|(a, b)| a == b)
        .count();
    let mut path: PathBuf = from.components().skip(common).map(|_| "..").collect();
    path.extend(to.components().skip(common));
    path
}

// A missing canonical directory can leave our own link dangling. Resolve
// existing ancestors, without folding away a nonexistent "missing/.." pair.
fn targets_missing(path: &Path, canon: &Path) -> bool {
    let mut suffix = Vec::new();
    for ancestor in path.ancestors() {
        if let Ok(mut physical) = ancestor.canonicalize() {
            physical.extend(suffix.into_iter().rev());
            return physical == canon;
        }
        let Some(name) = ancestor.file_name() else {
            break;
        };
        if !matches!(inspect(ancestor), Ok(None)) {
            break;
        }
        suffix.push(name);
    }
    false
}

fn check_link(link: &Destination, canon: &Destination, target: &Path, force: bool) -> Result<bool> {
    let Some(meta) = &link.previous else {
        return Ok(false);
    };
    if meta.is_symlink() {
        let existing = fs::read_link(&link.physical)?;
        if let Some(dir) = &canon.previous {
            if dir.is_dir() && link.physical.metadata().is_ok_and(|m| same(&m, dir)) {
                return Ok(existing == target);
            }
        } else if targets_missing(&link.parent().join(existing), &canon.physical) {
            return Ok(false);
        }
    }
    link.unmanaged(force)
}

fn install(base: &Path, args: &InstallArgs) -> Result<Report> {
    let canon = Destination::new(base, ".agents", args.project)?;
    let want_link = args.claude || (!args.project && !args.no_claude);
    let link = want_link
        .then(|| Destination::new(base, ".claude", args.project))
        .transpose()?;
    if let Some(link) = &link {
        ensure!(
            !canon.overlaps(link)?,
            "skill destinations overlap, use --no-claude"
        );
    }
    let current = match canon.current(args.force) {
        Ok(current) => current,
        Err(_) if args.force => false,
        Err(err) => return Err(err.context(format!("inspecting {}", canon.path.display()))),
    };
    let mut changes = Vec::new();
    if !current {
        changes.push((&canon, None));
    }
    let target = link
        .as_ref()
        .map(|l| relative_target(l.parent(), &canon.physical));
    if let (Some(link), Some(target)) = (&link, &target) {
        if !check_link(link, &canon, target, args.force)? {
            changes.push((link, Some(target.as_path())));
        }
    }

    let mut report = Report {
        skill: NAME,
        version: VERSION,
        scope: if args.project { "project" } else { "user" },
        status: if changes.is_empty() {
            "unchanged"
        } else if canon.previous.is_none() && link.as_ref().is_none_or(|l| l.previous.is_none()) {
            "installed"
        } else {
            "updated"
        },
        dir: canon.path.clone(),
        files: ["SKILL.md"],
        link: link.as_ref().map(|l| l.path.clone()),
        target: target.clone(),
        note: None,
    };
    if args.json {
        serde_json::to_string(&report).context("install paths must be valid UTF-8 for JSON")?;
    }
    if !changes.is_empty() {
        transaction::apply(&changes, || {
            let dir = canon.path.symlink_metadata()?;
            ensure!(dir.is_dir(), "installed skill is not a directory");
            if let Some(link) = &link {
                ensure!(
                    same(&dir, &link.path.metadata()?),
                    "Claude link does not resolve to {}",
                    canon.path.display()
                );
            }
            Ok(())
        })?;
    }
    if !args.project && want_link && plugin_enabled(base) == Some(true) {
        report.note = Some("Claude Code also has the strix plugin enabled. Remove the strix-review symlink and use --no-claude on future installs, or uninstall the plugin to avoid duplicates.".into());
    }
    Ok(report)
}
